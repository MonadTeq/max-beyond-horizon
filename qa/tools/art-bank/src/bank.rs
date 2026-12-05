//! The art bank: directory layout, asset classes and manifest tags
//! (`docs/development/hd-art-production.md`).
//!
//! The bank is a directory of lossless PNG sources next to the game, one file per
//! remaster manifest tag:
//!
//! ```text
//! max-brh-assets/hd/
//!   sources_x2/<tag>.png      presentation scale 2
//!   sources_x4/<tag>.png      presentation scale 4
//!   meta/recipe.json          how the sources were produced (method, counts)
//!   meta/sources.sha256       the frozen SHA-256 of every PNG
//! ```
//!
//! The file name **is** the tag, so the encoder (`remaster-encode`) can turn a
//! bank directory into `target/remaster/*.ktx2` + `remaster-manifest.json`
//! without a mapping table. Tags are built by `max_assets::remaster` (the R1
//! loader's own functions), never by string formatting in this tool, so the bank
//! cannot drift from what the client resolves at run time.
//!
//! Phase 0 authored every class as the exact `×S` nearest upscale of the original
//! data. Phase 1 replaced the unit body frames with xBRZ + index-domain
//! quantization ([`crate::scale`]); shadows, pictures and fonts remain the exact
//! nearest upscale. The transport is final in both phases, so the HD pipeline and
//! its VRAM accounting are exercised on a complete bank.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use remaster_encode::encode::Codec;

use max_assets::remaster::{
    chrome_image_tag, font_tag, sprite_frame_tag, sprite_shadow_tag, terrain_tile_tag, ui_skin_tag,
};

/// Bank directory relative to the repository root.
pub const BANK_DIR: &str = "max-brh-assets/hd";
/// Presentation scales the bank is authored for (`renderscale` ×2 and ×4, fork 3
/// of `remaster-hd.md`). `S = 1` is never banked: it is the byte-for-byte path.
pub const SCALES: [u32; 2] = [2, 4];
/// Name of the freeze list inside `meta/`.
pub const SOURCES_FILE: &str = "sources.sha256";
/// Name of the recipe description inside `meta/`.
pub const RECIPE_FILE: &str = "recipe.json";
/// Remaster output directory relative to the repository root (the R2 artifact).
pub const REMASTER_DIR: &str = "target/remaster";
/// Staging directory of the encoder input (the merged x2 + x4 bank).
pub const STAGING_DIR: &str = "target/art-bank-sources";
/// Root of the reproducibility replay (a fresh `extract --scales 4` comparison).
pub const REPRODUCE_DIR: &str = "target/art-bank-reproduce";

/// A tag wildcard the bank deliberately does not supply, with the reason.
///
/// Phase 0 had one entry here (the ×2 index sprites, because UASTC drifts the
/// index channel at ×2). Phase 1 supplies them through the **lossless** RGBA8 +
/// Zstandard transport instead (`hd-art-production.md`, variant b), so the list is
/// empty: no bank tag is a gap any more. The mechanism stays because a future
/// owner decision may exclude a class again, and the gates know how to read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GapPolicy {
    /// Tag wildcard recorded in the manifest (`unit_sprite_*_x2`).
    pub pattern: &'static str,
    /// Why the tags are not supplied, and what the runtime does instead.
    pub reason: &'static str,
    /// Class whose tags are skipped.
    pub class: AssetClass,
    /// Presentation scale whose tags are skipped.
    pub scale: u32,
}

/// The allowlisted gaps of the bank: none since Phase 1.
pub const GAP_POLICIES: [GapPolicy; 0] = [];

/// The gap policy of a tag: `Some` when the bank must not supply it.
///
/// A pure function of the tag, so the encoder and the gates cannot disagree about
/// what an allowlisted gap is.
pub fn gap_of_tag(tag: &str) -> Option<GapPolicy> {
    let class = AssetClass::of_tag(tag)?;
    let scale = scale_of_tag(tag)?;

    GAP_POLICIES
        .iter()
        .copied()
        .find(|policy| policy.class == class && policy.scale == scale)
}

/// The gap policy a manifest wildcard belongs to, if the wildcard is allowlisted.
pub fn gap_policy_of_pattern(pattern: &str) -> Option<GapPolicy> {
    GAP_POLICIES
        .iter()
        .copied()
        .find(|policy| policy.pattern == pattern)
}

/// Production class of an asset — the classes of the art plan, which decide the
/// encode codec and the gates that apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AssetClass {
    /// `.WRL` map tile, pre-baked RGBA with the map palette.
    TerrainTile,
    /// Unit sprite frame, an index map (`R` = palette index, `A` = coverage).
    UnitSprite,
    /// Unit sprite shadow, a darkening mask (`R` = mask level).
    UnitShadow,
    /// Window chrome / interface image, pre-baked RGBA.
    Chrome,
    /// Procedural UI box skin (`max_render::ui::UiBox`), pre-baked RGBA.
    UiSlot,
    /// Raster GNW font atlas, ink coverage in `A`.
    Font,
}

impl AssetClass {
    /// Every class, in bank/report order.
    pub const ALL: [Self; 6] = [
        Self::TerrainTile,
        Self::UnitSprite,
        Self::UnitShadow,
        Self::Chrome,
        Self::UiSlot,
        Self::Font,
    ];

    /// Stable name of the class (report column, `recipe.json`).
    pub const fn name(self) -> &'static str {
        match self {
            Self::TerrainTile => "terrain_tile",
            Self::UnitSprite => "unit_sprite",
            Self::UnitShadow => "unit_shadow",
            Self::Chrome => "chrome",
            Self::UiSlot => "ui",
            Self::Font => "font",
        }
    }

    /// Tag prefix of the class (the `remaster.rs` convention).
    pub const fn tag_prefix(self) -> &'static str {
        match self {
            Self::TerrainTile => "terrain_tile_",
            Self::UnitSprite => "unit_sprite_",
            Self::UnitShadow => "unit_shadow_",
            Self::Chrome => "chrome_",
            Self::UiSlot => "ui_",
            Self::Font => "font_",
        }
    }

    /// The class is index-domain: its payload is not a picture but a map of
    /// palette indices / coverage, so it must be encoded losslessly
    /// (`remaster-hd.md` §R4/§R6).
    pub const fn is_index_domain(self) -> bool {
        matches!(self, Self::UnitSprite | Self::UnitShadow | Self::Font)
    }

    /// The codec `assets[tag].path` points at for this class.
    ///
    /// Index-domain classes take UASTC (high quality, no BasisLZ codebooks that
    /// could shift an index); the picture classes keep ETC1S, which is several
    /// times smaller and there the difference is invisible at `×2`/`×4`.
    pub const fn primary_codec(self) -> Codec {
        if self.is_index_domain() {
            Codec::Uastc
        } else {
            Codec::Etc1s
        }
    }

    /// Class of a manifest tag; `None` for a tag this bank does not own.
    pub fn of_tag(tag: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|class| tag.starts_with(class.tag_prefix()))
    }
}

/// Presentation scale encoded in a `<tag>_x<S>` name.
///
/// Every tag of `max_assets::remaster` ends in `_x<S>`, so the scale is part of
/// the tag and the file name and the two bank directories are self-describing.
pub fn scale_of_tag(tag: &str) -> Option<u32> {
    let (_, digits) = tag.rsplit_once("_x")?;
    let scale: u32 = digits.parse().ok()?;

    (scale > 0 && digits.bytes().all(|byte| byte.is_ascii_digit())).then_some(scale)
}

/// The tag is carried by the **lossless** RGBA8 + Zstandard transport.
///
/// Variant b of the art plan. Phase 1 applies it to **every** unit body frame: at
/// ×2 a 4×4 UASTC block covers four source texels; at ×4 the xBRZ map is no
/// longer block-constant, so the block still has to represent four *different*
/// indices. Both cases drift, and only a lossless container keeps gate G2 exact.
/// The decoder must return the PNG bytes exactly; a single differing texel is a
/// gate failure.
pub fn transport_is_lossless(tag: &str) -> bool {
    AssetClass::of_tag(tag) == Some(AssetClass::UnitSprite)
}

/// One bank asset: its tag, class, size and RGBA8 pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    /// Manifest tag (also the PNG file stem).
    pub tag: String,
    /// Production class.
    pub class: AssetClass,
    /// Presentation scale the pixels were authored for.
    pub scale: u32,
    /// Width in texels.
    pub width: u32,
    /// Height in texels.
    pub height: u32,
    /// RGBA8 pixels, row-major: `width * height * 4` bytes.
    pub rgba: Vec<u8>,
    /// Palette indices the **original** frame used (`A != 0`), if the asset is an
    /// index map.
    ///
    /// This is the reference of gate G2 ("indices ⊆ source"): an xBRZ/quantized
    /// map may use only a subset of these indices, so containment must be tested
    /// against the original frame, not against the derived map. `None` for
    /// classes that are not index maps.
    pub origin_indices: Option<[bool; 256]>,
    /// Painted source pixels per palette-cycle group
    /// ([`crate::scale::SPRITE_CYCLE_RANGES`]), if the asset is a unit sprite.
    ///
    /// The reference of gate G2''': a quantizer over a wrong preview palette keeps
    /// every index inside `origin_indices` (the collapsed slot *is* in the frame)
    /// while moving the whole smoke of a factory into the light slots.
    pub origin_cycle_groups: Option<[u32; crate::scale::SPRITE_CYCLE_RANGES.len()]>,
}

impl Asset {
    /// Assembles an asset, validating the buffer length and deriving the class
    /// and the scale from the tag.
    pub fn new(tag: String, width: u32, height: u32, rgba: Vec<u8>) -> Result<Self> {
        let class =
            AssetClass::of_tag(&tag).with_context(|| format!("`{tag}` is not an art-bank tag"))?;
        let scale = scale_of_tag(&tag)
            .with_context(|| format!("`{tag}` has no `_x<S>` presentation scale"))?;

        anyhow::ensure!(width > 0 && height > 0, "`{tag}` has no texels");
        anyhow::ensure!(
            rgba.len() == width as usize * height as usize * 4,
            "`{tag}`: {} bytes for {width}x{height}",
            rgba.len()
        );

        Ok(Self {
            tag,
            class,
            scale,
            width,
            height,
            rgba,
            origin_indices: None,
            origin_cycle_groups: None,
        })
    }

    /// Attaches the index set of the original frame (gate G2's reference).
    pub fn with_origin_indices(mut self, indices: [bool; 256]) -> Self {
        self.origin_indices = Some(indices);

        self
    }

    /// Attaches the palette-cycle group counts of the original frame (gate G2''').
    pub fn with_origin_cycle_groups(
        mut self,
        groups: [u32; crate::scale::SPRITE_CYCLE_RANGES.len()],
    ) -> Self {
        self.origin_cycle_groups = Some(groups);

        self
    }

    /// PNG file name of the asset: the tag plus the extension.
    pub fn file_name(&self) -> String {
        format!("{}.png", self.tag)
    }

    /// Drain the pixels (the extractor streams assets through a sink).
    pub fn into_rgba(self) -> Vec<u8> {
        self.rgba
    }
}

/// Tag of a terrain tile (`terrain_tile_<WORLD>_<ID:03>_x<S>`).
pub fn terrain_tag(world: &str, tile_id: u16, scale: u32) -> String {
    terrain_tile_tag(world, tile_id, scale)
}

/// Base tag of a terrain tile without the presentation scale
/// (`terrain_tile_<WORLD>_<ID:03>`).
///
/// The per-texture AI previews are authored once and used for both scales, so
/// their file names carry the base tag; the scale suffix is added when the
/// quantized source is written into `sources_x<S>`.
pub fn terrain_base_tag(world: &str, tile_id: u16) -> String {
    terrain_tile_tag(world, tile_id, 1)
        .strip_suffix("_x1")
        .expect("terrain_tile_tag always ends in the presentation scale")
        .to_string()
}

/// Tag of a unit sprite frame (`unit_sprite_<RES>_<FRAME:03>_x<S>`).
pub fn sprite_tag(resource: &str, frame: u16, scale: u32) -> String {
    sprite_frame_tag(resource, frame, scale)
}

/// Tag of a unit shadow frame (`unit_shadow_<RES>_<FRAME:03>_x<S>`).
pub fn shadow_tag(resource: &str, frame: u16, scale: u32) -> String {
    sprite_shadow_tag(resource, frame, scale)
}

/// Tag of a chrome image (`chrome_<RES>_x<S>`).
pub fn chrome_tag(resource: &str, scale: u32) -> String {
    chrome_image_tag(resource, scale)
}

/// Tag of a procedural UI box skin (`ui_<SLOT>_x<S>`).
pub fn ui_tag(slot: &str, scale: u32) -> String {
    ui_skin_tag(slot, scale)
}

/// Tag of a font atlas (`font_<FONT>_x<S>`).
pub fn font_tag_of(font: &str, scale: u32) -> String {
    font_tag(font, scale)
}

/// Receives every extracted asset.
///
/// The bank writer stores it as a PNG, the `check` sink compares it with what is
/// already on disk — the extractors themselves do not care, which keeps them free
/// of file I/O and testable on a `Vec<Asset>`.
pub trait AssetSink {
    /// Handles one asset.
    fn asset(&mut self, asset: Asset) -> Result<()>;
}

impl AssetSink for Vec<Asset> {
    fn asset(&mut self, asset: Asset) -> Result<()> {
        self.push(asset);

        Ok(())
    }
}

/// The bank on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtBank {
    root: PathBuf,
}

impl ArtBank {
    /// The bank of the repository at `root`.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Repository root the bank belongs to.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `max-brh-assets/hd`.
    pub fn dir(&self) -> PathBuf {
        self.root.join(BANK_DIR)
    }

    /// Source directory of one presentation scale (`sources_x2`, `sources_x4`).
    pub fn sources(&self, scale: u32) -> PathBuf {
        self.dir().join(format!("sources_x{scale}"))
    }

    /// `max-brh-assets/hd/meta`.
    pub fn meta(&self) -> PathBuf {
        self.dir().join("meta")
    }

    /// The R2 remaster root the encoder writes (`target/remaster`).
    pub fn remaster(&self) -> PathBuf {
        self.root.join(REMASTER_DIR)
    }

    /// Flat staging directory the encoder reads (x2 and x4 merged).
    pub fn staging(&self) -> PathBuf {
        self.root.join(STAGING_DIR)
    }

    /// Root of the reproducibility replay (a fresh `extract --scales 4`).
    pub fn reproduce_dir(&self) -> PathBuf {
        self.root.join(REPRODUCE_DIR)
    }

    /// Data directory of the original game (`origins/max-original`).
    pub fn data_dir(&self) -> PathBuf {
        self.root.join("origins/max-original")
    }
}

/// Repository root: `--root`, next to the crate, or upwards from the CWD.
///
/// The same rule as `remaster-encode`: the first ancestor that carries
/// `origins/max-original/MAX.RES` is the root, so the tool works from anywhere in the
/// checkout.
pub fn find_root(arguments: &[String]) -> Result<PathBuf> {
    if let Some(index) = arguments.iter().position(|argument| argument == "--root") {
        let value = arguments
            .get(index + 1)
            .context("`--root` needs a directory")?;
        let path = PathBuf::from(value);

        return Ok(path.canonicalize().unwrap_or(path));
    }

    let candidates = [
        std::env::current_dir()?,
        Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf(),
    ];

    for start in candidates {
        for ancestor in start.ancestors() {
            if ancestor.join("origins/max-original").join("MAX.RES").is_file() {
                return Ok(ancestor.to_path_buf());
            }
        }
    }

    anyhow::bail!("cannot find the repository root (origins/max-original/MAX.RES); pass --root")
}

#[cfg(test)]
#[path = "bank_tests.rs"]
mod tests;
