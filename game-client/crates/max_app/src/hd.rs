//! HD presentation pipeline (`docs/development/remaster-hd.md` §R7).
//!
//! R3–R6 delivered the presentation adapters of the remaster in `max_render`
//! ([`HdTerrainAtlas`], [`HdSpriteBank`], [`HdChrome`], [`HdFonts`]). This
//! module is the application-side **switch and owner**: one [`HdPresenter`]
//! holds every layer of one [`RenderScale`], resolved once through the R1
//! loader ([`max_assets::remaster::RemasterCache`]), and hands the render
//! pipeline the pieces it needs.
//!
//! # Invariants
//!
//! * **Presentation only.** Nothing here is imported by `max_core`; the layers
//!   carry pixels, never simulation state. [`crate::App::render_frame`] — the
//!   1:1 frame every golden is taken from — never touches this module.
//! * **`S = 1` never loads the remaster.** [`HdPresenter::load`] with
//!   [`RenderScale::PixelPerfect`], and every layer constructor, resolve
//!   nothing: the byte-for-byte path stays byte-for-byte.
//! * **Per-asset fallback.** A tag the manifest does not list, a missing file,
//!   an undecodable `.ktx2` leaves that asset on the original `MAX.RES` path;
//!   [`Self::stats`] reports how many assets were actually substituted, so a
//!   partial remaster is visible in the log instead of silently ignored.
//! * **The terrain layer follows the loaded map.** The `terrain_tile_<WORLD>_<ID>`
//!   tag carries the planet resource name and the tile ids come from that
//!   planet's `.WRL`; the map itself is game data, so a campaign mission or a V70
//!   save can replace it after the presenter was built
//!   ([`HdPresenter::sync_terrain`]). Without that the HD frame would draw the
//!   launch planet's pictures with another planet's tile ids.
//!
//! # VRAM accounting
//!
//! [`HdStats`] sums the resident bytes of every decoded texture — HD tiles, HD
//! sprite index maps, HD chrome, font atlases, the SDF fields and the bounded
//! recolor cache. The R0 quota (`r0-measurements.md` §2.1: ≈105 MiB at
//! `S = 2`, ≈420 MiB at `S = 4` for a match working set) is checked against it
//! by the R7 gates. The SDF fields are additive and are loaded only in the HD
//! modes (the PixelPerfect early return never constructs a bank).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use max_assets::interface::{decode_ui_image, ui_images};
use max_assets::remaster::RemasterCache;
use max_core::enums::UnitType;
use max_render::buffer::RgbaBuffer;
use max_render::hd_chrome::{ChromeSource, HdChrome};
use max_render::hd_sprites::{HdRecolorState, HdSpriteBank, HdSpriteCache, HdSpriteRenderer};
use max_render::hd_terrain::HdTerrainAtlas;
use max_render::hd_text::HdFonts;
use max_render::hd_ui::{HdUiBank, HdUiCapture, HdUiRegistry};
use max_render::palette::{BrightnessLut, Palette};
use max_render::render_scale::RenderScale;

use crate::assets::Assets;

// The GPU sprite-pass source seam (`HdSpriteSource`) resolves textures from
// this presenter and the loaded assets; split under HR-2.2.
mod sprite_source;

pub use self::sprite_source::HdSpriteSource;

/// Directory name of the remaster root inside `target/` (R1/R2 convention).
pub const REMASTER_DIR: &str = "remaster";

/// VRAM quota of the match working set at `S = 2` (105 MiB).
///
/// R0 measured the working set of a match — one map's tiles, every unit sprite
/// and shadow, the window chrome, the panels and the fonts — at ≈105 MiB for
/// `×2` (`r0-measurements.md` §2.1). The §R7 gate keeps the decoded HD layers
/// below that number.
pub const VRAM_QUOTA_X2_BYTES: usize = 105 * 1024 * 1024;

/// VRAM quota of the match working set at `S = 4` (420 MiB, R0 §2.1).
pub const VRAM_QUOTA_X4_BYTES: usize = 420 * 1024 * 1024;

/// The VRAM quota of `scale`; `0` for [`RenderScale::PixelPerfect`] — the
/// pixel-perfect mode keeps no HD layer resident at all.
pub const fn vram_quota(scale: RenderScale) -> usize {
    match scale {
        RenderScale::PixelPerfect => 0,
        RenderScale::Hd2 => VRAM_QUOTA_X2_BYTES,
        RenderScale::Hd4 => VRAM_QUOTA_X4_BYTES,
    }
}

/// Default remaster root: `<game_root>/remaster` (the portable catalog).
///
/// The HD package is part of the distribution (`distro-installers.md` §B), so the
/// layers are expected next to the executable. A development checkout keeps R2's
/// artifact location `<workspace>/game-client/target/remaster`: it is used when the
/// game root has no `remaster/` but carries the `game-client/` workspace directory.
/// Without a game root the path stays relative to the working directory, which
/// never blocks the launch — a missing manifest simply means "no HD assets" and
/// every layer falls back.
pub fn default_remaster_root(game_root: Option<&Path>) -> PathBuf {
    let Some(root) = game_root else {
        return PathBuf::from("target").join(REMASTER_DIR);
    };
    let portable = root.join(REMASTER_DIR);

    if portable.is_dir() {
        return portable;
    }

    // The remaster-encode/art-bank tools write the bank into the repository's
    // `target/remaster` (repo-root target, gitignored). The dev layout also
    // keeps a legacy workspace target location.
    let repo_target = root.join("target").join(REMASTER_DIR);

    if repo_target.is_dir() {
        return repo_target;
    }

    let workspace = root.join("game-client");

    if workspace.is_dir() {
        return workspace.join("target").join(REMASTER_DIR);
    }

    portable
}

/// An HD sprite bank of one `MAX.RES` sprite resource.
struct UnitBank {
    bank: HdSpriteBank,
}

/// Every HD layer of one presentation scale.
///
/// Constructed once per launch (HD mode only) and passed to
/// [`crate::App::render_frame_hd`]. The presenter is the only owner of the
/// decoded remaster textures; the render pipeline borrows it.
pub struct HdPresenter {
    /// Presentation scale of the layers (`S ∈ {2, 4}`; `PixelPerfect` = empty).
    scale: RenderScale,
    /// Remaster root the layers were resolved from (diagnostics).
    root: PathBuf,
    /// HD terrain atlas of the loaded map, if the map has any HD tile.
    terrain: Option<HdTerrainAtlas>,
    /// Planet resource name the HD terrain atlas was resolved for
    /// (`terrain_tile_<WORLD>_<ID>`); empty when the caller supplied the layers.
    terrain_world: String,
    /// HD window chrome (`FRAMEPIC`/`PANELTOP`/`PANELBTM`).
    chrome: HdChrome,
    /// The original palette chrome — the per-asset fallback source.
    chrome_source: Option<ChromeSource>,
    /// Lazily resolved HD textures of every further `MAX.RES` interface picture
    /// (buttons, fields, lists, menu backgrounds), with a bounded cache.
    ui: Option<HdUiBank>,
    /// HD raster GNW font atlases.
    fonts: HdFonts,
    /// HD sprite banks, one per resolved `MAX.RES` sprite resource.
    banks: Vec<UnitBank>,
    /// `UnitType` → index in `banks`.
    bank_index: HashMap<UnitType, usize>,
    /// `UnitType` → stable sprite id used in the GPU sprite-pass texture keys.
    ///
    /// The id is the index of the sprite resource in the asset order, so it is
    /// assigned to every loaded sprite (including one without any HD asset):
    /// the GPU pass falls back to the 1:1 source frame for those keys.
    sprite_ids: HashMap<UnitType, u16>,
    /// Unit type of every id in [`Self::sprite_ids`].
    sprite_types: Vec<UnitType>,
    /// Recolored sprite textures, bounded and shared by every bank.
    cache: HdSpriteCache,
    /// Resident bytes of the GPU sprite-pass caches (diagnostics / `HdStats`).
    gpu_sprite_bytes: usize,
}

impl std::fmt::Debug for HdPresenter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HdPresenter")
            .field("scale", &self.scale)
            .field("root", &self.root)
            .field("banks", &self.banks.len())
            .field("stats", &self.stats())
            .finish()
    }
}

impl HdPresenter {
    /// An empty presenter: every drawer falls back to the original path.
    pub fn empty(scale: RenderScale) -> Self {
        Self {
            scale,
            root: PathBuf::new(),
            terrain: None,
            terrain_world: String::new(),
            chrome: HdChrome::empty(scale),
            chrome_source: None,
            ui: None,
            fonts: HdFonts::empty(scale),
            banks: Vec::new(),
            bank_index: HashMap::new(),
            sprite_ids: HashMap::new(),
            sprite_types: Vec::new(),
            cache: HdSpriteCache::new(),
            gpu_sprite_bytes: 0,
        }
    }

    /// Resolves every HD layer of `scale` from `root` for the loaded assets.
    ///
    /// In [`RenderScale::PixelPerfect`] nothing is read: the 1:1 path must not
    /// depend on the remaster being present.
    ///
    /// The terrain tags use the map resource name (`GREEN_1`, …), the sprite
    /// tags the `MAX.RES` resource of each loaded sprite (`TANK`, …), the chrome
    /// tags the interface image names (`FRAMEPIC`, …) and the font tags the GNW
    /// file stems (`FONT1`, …) — the conventions of
    /// [`max_assets::remaster`].
    pub fn load(assets: &Assets, scale: RenderScale, root: impl AsRef<Path>) -> Self {
        let root = root.as_ref().to_path_buf();

        if !scale.is_hd() {
            let mut presenter = Self::empty(scale);
            presenter.root = root;

            return presenter;
        }

        let cache = RemasterCache::open(&root);
        let terrain =
            HdTerrainAtlas::load(&cache, &assets.world_name, assets.terrain.clone(), scale);
        let chrome = HdChrome::load(&cache, scale);
        let fonts = HdFonts::load(&cache, scale);
        let mut banks = Vec::new();
        let mut bank_index = HashMap::new();
        let mut sprite_ids = HashMap::new();
        let mut sprite_types = Vec::new();

        for sprite in assets.sprites() {
            let id = u16::try_from(sprite_types.len()).unwrap_or(u16::MAX);
            sprite_ids.insert(sprite.unit_type, id);
            sprite_types.push(sprite.unit_type);

            let bank = HdSpriteBank::load(
                &cache,
                &sprite.sprite_name,
                sprite.sheet.clone(),
                sprite.shadow.clone(),
                scale,
            )
            .with_id(id);

            if bank.is_hd() {
                bank_index.insert(sprite.unit_type, banks.len());
                banks.push(UnitBank { bank });
            }
        }

        let ui = ui_registry(assets).map(|registry| HdUiBank::new(cache, scale, registry));

        Self {
            scale,
            root,
            terrain: Some(terrain),
            terrain_world: assets.world_name.clone(),
            chrome,
            chrome_source: assets.chrome.as_ref().map(chrome_source),
            ui,
            fonts,
            banks,
            bank_index,
            sprite_ids,
            sprite_types,
            cache: HdSpriteCache::new(),
            gpu_sprite_bytes: 0,
        }
    }

    /// A presenter from already decoded layers (tests, or a caller that
    /// resolves the remaster itself). Banks are added with [`Self::with_bank`].
    pub fn with_layers(
        scale: RenderScale,
        terrain: Option<HdTerrainAtlas>,
        chrome: HdChrome,
        fonts: HdFonts,
    ) -> Self {
        Self {
            scale,
            root: PathBuf::new(),
            terrain,
            terrain_world: String::new(),
            chrome,
            chrome_source: None,
            ui: None,
            fonts,
            banks: Vec::new(),
            bank_index: HashMap::new(),
            sprite_ids: HashMap::new(),
            sprite_types: Vec::new(),
            cache: HdSpriteCache::new(),
            gpu_sprite_bytes: 0,
        }
    }

    /// Adds an HD sprite bank to a presenter built with [`Self::with_layers`].
    pub fn with_bank(mut self, unit_type: UnitType, bank: HdSpriteBank) -> Self {
        let id = u16::try_from(self.sprite_types.len()).unwrap_or(u16::MAX);
        self.sprite_ids.insert(unit_type, id);
        self.sprite_types.push(unit_type);

        let bank = bank.with_id(id);
        self.bank_index.insert(unit_type, self.banks.len());
        self.banks.push(UnitBank { bank });

        self
    }

    /// Adds the original palette chrome as the per-asset fallback source.
    pub fn with_chrome_source(mut self, source: ChromeSource) -> Self {
        self.chrome_source = Some(source);

        self
    }

    /// Adds the lazy interface-picture bank (tests, or a caller that resolves the
    /// pictures itself).
    pub fn with_ui_bank(mut self, bank: HdUiBank) -> Self {
        self.ui = Some(bank);

        self
    }

    /// Presentation scale of the layers.
    pub fn scale(&self) -> RenderScale {
        self.scale
    }

    /// `true` in the HD modes (`S > 1`).
    pub fn is_hd(&self) -> bool {
        self.scale.is_hd()
    }

    /// Remaster root the layers were resolved from.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// HD terrain atlas, if one was built.
    pub fn terrain(&self) -> Option<&HdTerrainAtlas> {
        self.terrain.as_ref()
    }

    /// Planet resource name the HD terrain atlas was resolved for (`GREEN_5`).
    ///
    /// Empty when the caller supplied the layer through [`Self::with_layers`]:
    /// such a presenter does not own a remaster root and never re-resolves it.
    pub fn terrain_world(&self) -> &str {
        &self.terrain_world
    }

    /// Re-resolves the HD terrain atlas when the application's map changed.
    ///
    /// The terrain tag is `terrain_tile_<WORLD>_<ID>`: it carries the **planet
    /// resource name** (`GREEN_5`), and every tile id is the id of that planet's
    /// `.WRL`. A presenter resolved for one planet therefore substitutes that
    /// planet's pictures for every id — on another planet's map it draws the
    /// wrong tiles (`S = 2` shows a different picture than the 1:1 frame).
    ///
    /// The shell builds the presenter once, from the assets of the launch
    /// planet; a campaign mission or a V70 save then swaps the map underneath
    /// it through `install_save_planet` (`SAVELOAD_LoadFormatV70`). Calling this
    /// after the swap keeps the HD layer on the same map as the 1:1 renderer:
    /// the tag, the tile ids and the palette all come from `assets`.
    ///
    /// A no-op when the presenter already serves this map, in
    /// [`RenderScale::PixelPerfect`] (it owns no HD layer), and for a presenter
    /// whose layers the caller supplied ([`Self::with_layers`]): there is no
    /// remaster root to resolve against.
    ///
    /// Returns `true` when the terrain layer was rebuilt. Presentation only —
    /// nothing here is visible to `max_core`.
    pub fn sync_terrain(&mut self, assets: &Assets) -> bool {
        if !self.scale.is_hd() || self.root.as_os_str().is_empty() {
            return false;
        }

        let same_world = self.terrain_world == assets.world_name;
        let same_tiles = self.terrain.as_ref().map(HdTerrainAtlas::tile_count)
            == Some(assets.terrain.tile_count());

        if same_world && same_tiles {
            return false;
        }

        let cache = RemasterCache::open(&self.root);
        let terrain = HdTerrainAtlas::load(
            &cache,
            &assets.world_name,
            assets.terrain.clone(),
            self.scale,
        );
        self.terrain = Some(terrain);
        self.terrain_world = assets.world_name.clone();

        true
    }

    /// HD window chrome.
    pub fn chrome(&self) -> &HdChrome {
        &self.chrome
    }

    /// The original palette chrome used as the fallback source.
    pub fn chrome_source(&self) -> Option<&ChromeSource> {
        self.chrome_source.as_ref()
    }

    /// Shared content-key registry of the interface pictures, if the HD layer is
    /// active (the 1:1 path never builds one).
    pub fn ui_registry(&self) -> Option<&Arc<HdUiRegistry>> {
        self.ui.as_ref().map(HdUiBank::registry_arc)
    }

    /// Applies a captured 1:1 interface layer to the `×S` frame.
    ///
    /// Every recorded `MAX.RES` picture with an HD texture is redrawn at `×S`;
    /// the pixels painted over it stay the exact 1:1 picture (per-asset
    /// fallback). Returns the number of substituted pictures.
    pub fn apply_ui_capture(
        &mut self,
        dst: &mut RgbaBuffer,
        layer: &RgbaBuffer,
        capture: &HdUiCapture,
        factor: u32,
    ) -> usize {
        match self.ui.as_mut() {
            Some(ui) => ui.apply(dst, layer, capture, factor),
            None => 0,
        }
    }

    /// Number of interface-picture textures currently resident.
    pub fn ui_count(&self) -> usize {
        self.ui.as_ref().map(HdUiBank::count).unwrap_or(0)
    }

    /// Resident bytes of the interface-picture cache.
    pub fn ui_bytes(&self) -> usize {
        self.ui.as_ref().map(HdUiBank::bytes).unwrap_or(0)
    }

    /// Budget of the interface-picture cache at this presentation scale.
    pub fn ui_budget(&self) -> usize {
        self.ui.as_ref().map(HdUiBank::budget).unwrap_or(0)
    }

    /// HD font atlases.
    pub fn fonts(&self) -> &HdFonts {
        &self.fonts
    }

    /// Whether `unit_type` has an HD sprite bank (at least one HD frame).
    pub fn has_sprite(&self, unit_type: UnitType) -> bool {
        self.bank_index.contains_key(&unit_type)
    }

    /// Stable GPU sprite id of `unit_type` (assigned to every loaded sprite,
    /// HD or not); `None` when the type has no loaded sprite resource.
    pub fn sprite_id(&self, unit_type: UnitType) -> Option<u16> {
        self.sprite_ids.get(&unit_type).copied()
    }

    /// Unit type of a stable GPU sprite id.
    pub fn sprite_type_by_id(&self, id: u16) -> Option<UnitType> {
        self.sprite_types.get(usize::from(id)).copied()
    }

    /// The HD bank whose stable id is `id` (`None` for a source-fallback sprite).
    pub fn bank_by_id(&self, id: u16) -> Option<&HdSpriteBank> {
        self.banks
            .iter()
            .map(|bank| &bank.bank)
            .find(|bank| bank.id() == id)
    }

    /// The HD bank of `unit_type`, if the type has an HD asset.
    pub fn sprite_bank(&self, unit_type: UnitType) -> Option<&HdSpriteBank> {
        let index = *self.bank_index.get(&unit_type)?;

        self.banks.get(index).map(|bank| &bank.bank)
    }

    /// Records the resident GPU sprite-cache bytes for [`Self::stats`].
    pub fn set_gpu_sprite_bytes(&mut self, bytes: usize) {
        self.gpu_sprite_bytes = bytes;
    }

    /// `true` when the map can be drawn from HD layers at all (tiles or
    /// sprites). Without it the HD frame keeps the `×S` upscale of the 1:1 map.
    pub fn has_map_content(&self) -> bool {
        !self.banks.is_empty()
            || self
                .terrain
                .as_ref()
                .is_some_and(|terrain| terrain.hd_tile_count() > 0)
    }

    /// `true` when at least one layer substituted an original asset.
    pub fn has_any(&self) -> bool {
        self.has_map_content()
            || self.chrome.hd_count() > 0
            || self.ui_count() > 0
            || self.fonts.hd_count() > 0
    }

    /// The recolor cache (diagnostics and the VRAM accounting).
    pub fn sprite_cache(&self) -> &HdSpriteCache {
        &self.cache
    }

    /// Draws the window background: the HD `FRAMEPIC` when resolved, otherwise
    /// the original palette `FRAMEPIC` nearest-scaled to the render frame.
    ///
    /// Returns `false` when neither is available (the caller keeps the frame it
    /// has). The fallback is the per-asset rule of the remaster: a partial
    /// remaster still renders.
    ///
    /// The **in-game** frame does not use this drawer: it calls
    /// [`Self::draw_chrome_frame_identity_at`] so the interface stays the exact
    /// nearest `×S` upscale of the 1:1 layer (`remaster-hd.md` §R5).
    pub fn draw_chrome_frame(&self, frame: &mut RgbaBuffer) -> bool {
        self.draw_chrome_frame_at(frame, self.scale.scale())
    }

    /// [`Self::draw_chrome_frame`] at a raw render factor (`S·aa` in the SSAA
    /// pass): the `×S` chrome picture is stretched over the whole frame, so each
    /// texel becomes an `aa × aa` block and the box resolve returns the exact
    /// `×S` picture — the raster interface chrome stays crisp
    /// (`docs/development/ssaa-design.md`).
    pub fn draw_chrome_frame_at(&self, frame: &mut RgbaBuffer, factor: u32) -> bool {
        if !self.is_hd() {
            return false;
        }

        match self.chrome_source.as_ref() {
            Some(source) => {
                self.chrome
                    .draw_frame_with_fallback_at(frame, source, factor)
                    > 0
            }
            None => self.chrome.draw_frame_at(frame, factor).is_some(),
        }
    }

    /// Draws the window background as the **exact nearest `×S` upscale** of the
    /// original palette `FRAMEPIC`.
    ///
    /// This is the in-game rule (`remaster-hd.md` §R5): the 640×480 interface —
    /// window chrome, panels, buttons, dialogs — is laid out at 1:1 and enters
    /// the HD frame pixel-exact, so the button captions the panels draw over the
    /// pictures, the palette dither and the bevels of the original survive
    /// unchanged. The HD `FRAMEPIC` and the HD interface pictures are **not**
    /// applied there: the bank's interface class is either xBRZ-upscaled or the
    /// accepted external-AI render (`hd-art-production.md` §R5 Phase 5), and both
    /// requantize every picture texel and brighten the edges — measured on the
    /// 2026-12-01 in-game frame as `+35` levels on the panel border and a bright
    /// fringe around every label.
    ///
    /// Returns `false` when no palette chrome is loaded (the caller keeps the
    /// frame it has); [`RenderScale::PixelPerfect`] never reaches the HD frame.
    pub fn draw_chrome_frame_identity_at(&self, frame: &mut RgbaBuffer, factor: u32) -> bool {
        if !self.is_hd() {
            return false;
        }

        match self.chrome_source.as_ref() {
            Some(source) => source.draw_frame_at(frame, factor) > 0,
            None => false,
        }
    }

    /// The HD bank of `unit_type` and the shared recolor cache, ready to draw.
    ///
    /// The two borrows are disjoint fields of the presenter so the caller can
    /// hold the renderer (which borrows the bank) while passing the cache to
    /// every draw call — [`HdSpriteRenderer`] needs both. `None` when the type
    /// has no HD asset: the caller then draws the original sprite.
    pub fn sprite_render_context<'a>(
        &'a mut self,
        unit_type: UnitType,
        palette: &'a Palette,
        brightness: &'a BrightnessLut,
        state: HdRecolorState,
    ) -> Option<(HdSpriteRenderer<'a>, &'a mut HdSpriteCache)> {
        let index = *self.bank_index.get(&unit_type)?;
        let bank: &'a HdSpriteBank = &self.banks.get(index)?.bank;
        let renderer = HdSpriteRenderer::new(bank, palette, brightness, state);
        let cache: &'a mut HdSpriteCache = &mut self.cache;

        Some((renderer, cache))
    }

    /// Resident bytes and asset counts of every HD layer.
    pub fn stats(&self) -> HdStats {
        let tiles_bytes = self.terrain.as_ref().map(terrain_bytes).unwrap_or(0);
        let hd_tiles = self
            .terrain
            .as_ref()
            .map(HdTerrainAtlas::hd_tile_count)
            .unwrap_or(0);
        let hd_sprites: usize = self
            .banks
            .iter()
            .map(|bank| bank.bank.hd_frame_count())
            .sum();
        let hd_shadows: usize = self
            .banks
            .iter()
            .map(|bank| bank.bank.hd_shadow_count())
            .sum();
        let sprites_bytes: usize = self.banks.iter().map(|bank| bank_bytes(&bank.bank)).sum();
        let sdf_frames: usize = self
            .banks
            .iter()
            .map(|bank| bank.bank.sdf_frame_count())
            .sum();
        let sdf_bytes: usize = self.banks.iter().map(|bank| bank.bank.sdf_bytes()).sum();

        HdStats {
            hd_tiles,
            hd_sprites,
            hd_shadows,
            hd_chrome: self.chrome.hd_count(),
            hd_ui: self.ui_count(),
            hd_fonts: self.fonts.hd_count(),
            tiles_bytes,
            sprites_bytes,
            chrome_bytes: self.chrome.bytes(),
            ui_bytes: self.ui_bytes(),
            fonts_bytes: fonts_bytes(&self.fonts),
            cache_bytes: self.cache.bytes(),
            sdf_frames,
            sdf_bytes,
            gpu_sprite_bytes: self.gpu_sprite_bytes,
        }
    }

    /// Resident bytes of every decoded HD texture (the VRAM gate of §R7).
    pub fn vram_bytes(&self) -> usize {
        self.stats().total_bytes()
    }

    /// Number of HD sprite banks (`0..=sprite count`).
    pub fn bank_count(&self) -> usize {
        self.banks.len()
    }
}

/// The original palette chrome of `MAX.RES` as the HD fallback source.
fn chrome_source(chrome: &crate::chrome::Chrome) -> ChromeSource {
    ChromeSource::with_panels(
        chrome.frame.clone(),
        chrome.panel_top.clone(),
        chrome.panel_bottom.clone(),
    )
}

/// Content-key registry of every `MAX.RES` interface picture.
///
/// The registry maps a decoded `SimpleImage`/`BigImage` back to its resource name
/// (the bank tag `chrome_<RES>_x<S>`); it is built from the shared
/// `max_assets::interface` enumeration, so the client and the art bank always
/// agree on what an interface picture is. The `FRAMEPIC` window palette is part
/// of the registry: a draw with a different palette (the landing screen overrides
/// indices 64…159 with the `.WRL` palette) is never substituted.
fn ui_registry(assets: &Assets) -> Option<Arc<HdUiRegistry>> {
    let frame = &assets.chrome.as_ref()?.frame;
    let mut window = [[0_u8; 3]; 256];

    for (index, slot) in window.iter_mut().enumerate() {
        *slot = frame.color(index as u8);
    }

    let entries = ui_images(&assets.max_res).into_iter().filter_map(|image| {
        decode_ui_image(&assets.max_res, &image)
            .map(|decoded| (decoded.content_key(), image.name.clone()))
    });

    Some(Arc::new(HdUiRegistry::new(entries, window)))
}

/// Resident bytes of the HD terrain atlas (RGBA8 tiles + animated index maps).
fn terrain_bytes(atlas: &HdTerrainAtlas) -> usize {
    let textures: usize = (0..atlas.tile_count())
        .filter_map(|tile_id| atlas.hd_tile(tile_id))
        .map(|tile| tile.pixels().len())
        .sum();

    textures + atlas.index_bytes()
}

/// Resident bytes of the HD index maps of one sprite bank.
///
/// An index map keeps two bytes per texel — the palette index and the coverage
/// — not four: the HD sprite asset is a map, not a picture
/// (`max_render::hd_sprites`).
fn bank_bytes(bank: &HdSpriteBank) -> usize {
    let frames: usize = (0..bank.frame_count())
        .filter_map(|index| bank.hd_frame(index))
        .map(|frame| frame.map().len() * 2)
        .sum();
    let shadows: usize = (0..bank.frame_count())
        .filter_map(|index| bank.hd_shadow(index))
        .map(|shadow| shadow.mask().len() * 2)
        .sum();

    frames + shadows
}

/// Resident bytes of the font atlases (one coverage byte per texel).
fn fonts_bytes(fonts: &HdFonts) -> usize {
    max_render::text::GnwFontId::ALL
        .into_iter()
        .filter_map(|id| fonts.font(id).atlas())
        .map(|atlas| atlas.width() as usize * atlas.height() as usize)
        .sum()
}

/// Asset counts and resident bytes of the HD layers of one presentation scale.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HdStats {
    /// HD terrain tiles substituted (`0..=tile count`).
    pub hd_tiles: usize,
    /// HD sprite frames substituted.
    pub hd_sprites: usize,
    /// HD shadow masks substituted.
    pub hd_shadows: usize,
    /// HD chrome images (`FRAMEPIC`/panels/named images).
    pub hd_chrome: usize,
    /// Interface-picture textures currently resident in the lazy cache.
    pub hd_ui: usize,
    /// Fonts with an HD atlas (`0..=3`).
    pub hd_fonts: usize,
    /// Bytes of the decoded HD tiles.
    pub tiles_bytes: usize,
    /// Bytes of the HD sprite index maps.
    pub sprites_bytes: usize,
    /// Bytes of the decoded HD chrome.
    pub chrome_bytes: usize,
    /// Bytes of the resident interface-picture textures.
    pub ui_bytes: usize,
    /// Bytes of the font atlases.
    pub fonts_bytes: usize,
    /// Bytes of the recolored sprite cache.
    pub cache_bytes: usize,
    /// SDF fields substituted (additive presentation layer).
    pub sdf_frames: usize,
    /// Bytes of the decoded R8 SDF fields (`width * height` each).
    pub sdf_bytes: usize,
    /// Resident bytes of the GPU sprite-pass caches (index maps, shadow masks,
    /// palette LUTs), recorded from the presenter; the R8 SDF fields are in
    /// [`Self::sdf_bytes`].
    pub gpu_sprite_bytes: usize,
}

impl HdStats {
    /// Resident bytes of every HD texture.
    pub fn total_bytes(&self) -> usize {
        self.tiles_bytes
            + self.sprites_bytes
            + self.chrome_bytes
            + self.ui_bytes
            + self.fonts_bytes
            + self.cache_bytes
            + self.sdf_bytes
            + self.gpu_sprite_bytes
    }

    /// Resident bytes in MiB (`f64`, for logs and the quota check).
    pub fn total_mib(&self) -> f64 {
        self.total_bytes() as f64 / (1024.0 * 1024.0)
    }

    /// Total number of substituted assets.
    pub fn substituted(&self) -> usize {
        self.hd_tiles
            + self.hd_sprites
            + self.hd_shadows
            + self.hd_chrome
            + self.hd_ui
            + self.hd_fonts
    }

    /// The decoded layers fit the VRAM quota of `scale` (`r0-measurements.md` §2.1).
    pub fn fits_quota(&self, scale: RenderScale) -> bool {
        self.total_bytes() <= vram_quota(scale)
    }
}

#[cfg(test)]
#[path = "hd_tests.rs"]
mod tests;
