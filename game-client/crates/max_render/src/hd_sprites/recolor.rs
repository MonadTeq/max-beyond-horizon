//! The CPU recolor of HD sprites: the palette LUT of a recolor state, the
//! recolored RGBA8 texture and its bounded cache.
//!
//! Split from `hd_sprites` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Palette LUT
// ---------------------------------------------------------------------------

/// The 256-entry CPU palette LUT of one recolor state.
///
/// Entry `i` is `palette[brightness[team[i]]]` — the exact expression
/// [`SpriteRenderer::color_for`] evaluates per pixel, evaluated once for every
/// index. The palette snapshot is passed in already rotated by
/// [`IndexPaletteLut::with_cycles`], so the LUT also covers the palette cycles
/// (beacons, drill indicator).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndexPaletteLut {
    colors: [Rgba; PALETTE_SIZE],
}

impl IndexPaletteLut {
    /// LUT of `team` and brightness `level` (0..=7) over a palette snapshot.
    pub fn new(palette: &Palette, brightness: &BrightnessLut, team: ColorLut, level: u8) -> Self {
        let level = level.min(FULL_BRIGHTNESS_LEVEL);
        let mut colors = [Rgba::TRANSPARENT; PALETTE_SIZE];

        for (index, color) in colors.iter_mut().enumerate() {
            let team_index = team.map(index as u8);
            let level_index = brightness.map(level, team_index);

            *color = palette.rgba(level_index);
        }

        Self { colors }
    }

    /// LUT over the palette snapshot of `cycles` — [`rotate_palette`] first,
    /// then the team/brightness LUT, exactly like the app passes its animated
    /// palette to [`SpriteRenderer`].
    pub fn with_cycles(
        palette: &Palette,
        cycles: &ColorCycles,
        brightness: &BrightnessLut,
        team: ColorLut,
        level: u8,
    ) -> Self {
        let snapshot = rotate_palette(palette, cycles);

        Self::new(&snapshot, brightness, team, level)
    }

    /// LUT of an existing renderer (the fallback path and the tests use it to
    /// prove both paths agree).
    pub fn from_renderer(renderer: &SpriteRenderer<'_>) -> Self {
        let mut colors = [Rgba::TRANSPARENT; PALETTE_SIZE];

        for (index, color) in colors.iter_mut().enumerate() {
            *color = renderer.color_for(index as u8);
        }

        Self { colors }
    }

    /// Color of a palette index after team, brightness and cycles.
    pub fn color(&self, index: u8) -> Rgba {
        self.colors[usize::from(index)]
    }

    /// The whole table.
    pub fn colors(&self) -> &[Rgba; PALETTE_SIZE] {
        &self.colors
    }
}

// ---------------------------------------------------------------------------
// Recolored texture and its cache
// ---------------------------------------------------------------------------

/// A recolored HD sprite: RGBA8 texels, ready to be uploaded or blitted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HdSpriteTexture {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl HdSpriteTexture {
    /// Recolors an index map through the LUT: transparent texels stay
    /// transparent, painted ones take the LUT color with the texel coverage as
    /// alpha (`255` for a hard-edged asset, so the result matches
    /// [`SpriteRenderer`] byte for byte).
    pub fn from_index_map(map: &HdIndexMap, lut: &IndexPaletteLut) -> Self {
        let mut rgba = Vec::with_capacity(map.len() * 4);

        for texel in 0..map.len() {
            let coverage = map.coverage[texel];

            if coverage == 0 {
                rgba.extend_from_slice(&Rgba::TRANSPARENT.to_rgba());
                continue;
            }

            let color = lut.color(map.payload[texel]);

            rgba.extend_from_slice(&[color.r, color.g, color.b, coverage]);
        }

        Self {
            width: map.width,
            height: map.height,
            rgba,
        }
    }

    /// Width in texels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in texels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// RGBA8 texels, row-major.
    pub fn pixels(&self) -> &[u8] {
        &self.rgba
    }

    /// Texel color; `None` outside the texture.
    pub fn texel(&self, x: u32, y: u32) -> Option<Rgba> {
        if x >= self.width || y >= self.height {
            return None;
        }

        let offset = (y as usize * self.width as usize + x as usize) * 4;

        Some(Rgba::from_rgba([
            self.rgba[offset],
            self.rgba[offset + 1],
            self.rgba[offset + 2],
            self.rgba[offset + 3],
        ]))
    }
}

/// The recolor state of a unit sprite: team, brightness level and the palette
/// cycle frame.
///
/// [`Self::cycles`] is [`ColorCycles::step_signature`] — the palette snapshot
/// depends only on the step counts, so the array is the complete identity of
/// the "cycle frame" part of a cache key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HdRecolorState {
    /// Team whose [`ColorLut`] recolors the command slots.
    pub team: TeamColors,
    /// Brightness level (clamped to 0..=7 on use).
    pub brightness: u8,
    /// Palette cycle frame ([`ColorCycles::step_signature`]).
    pub cycles: [u64; COLOR_CYCLES.len()],
}

impl Default for HdRecolorState {
    fn default() -> Self {
        Self {
            team: TeamColors::Gray,
            brightness: FULL_BRIGHTNESS_LEVEL,
            cycles: [0; COLOR_CYCLES.len()],
        }
    }
}

impl HdRecolorState {
    /// State with the palette cycles at their initial position (`dt = 0`).
    pub fn new(team: TeamColors, brightness: u8) -> Self {
        Self {
            team,
            brightness,
            cycles: [0; COLOR_CYCLES.len()],
        }
    }

    /// The same state at the cycle frame of `cycles`.
    pub fn with_cycles(self, cycles: &ColorCycles) -> Self {
        Self {
            cycles: cycles.step_signature(),
            ..self
        }
    }

    /// The cycle clock of the state (for [`IndexPaletteLut::with_cycles`]).
    pub fn clock(self) -> ColorCycles {
        ColorCycles::from_step_counts(&self.cycles)
    }

    /// Brightness level clamped to 0..=7 (as [`SpriteRenderer`] does).
    pub fn level(self) -> u8 {
        self.brightness.min(FULL_BRIGHTNESS_LEVEL)
    }
}

/// Identity of a cached recolored texture: `(sprite, team, brightness,
/// cycle frame)`.
///
/// `sprite` is the caller-assigned stable id of the sprite resource
/// ([`HdSpriteBank::with_id`]), `frame` the frame inside that bank: one cache
/// may serve several banks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HdSpriteKey {
    /// Stable id of the sprite resource (`0` when the caller has only one bank).
    pub sprite: u16,
    /// Frame index inside the bank.
    pub frame: u16,
    /// Team of the recolor.
    pub team: TeamColors,
    /// Brightness level of the recolor.
    pub brightness: u8,
    /// Palette cycle frame ([`ColorCycles::step_signature`]).
    pub cycles: [u64; COLOR_CYCLES.len()],
}

impl HdSpriteKey {
    /// Key of frame `frame` of sprite `sprite` in `state`.
    pub fn new(sprite: u16, frame: u16, state: HdRecolorState) -> Self {
        Self {
            sprite,
            frame,
            team: state.team,
            brightness: state.level(),
            cycles: state.cycles,
        }
    }
}

/// Cache of recolored HD textures, keyed by [`HdSpriteKey`].
///
/// Recoloring is a full pass over the HD index map, so the result is kept: a
/// unit of one team at one brightness inside one palette-cycle frame is
/// recolored once. The cache is bounded ([`Self::with_limit`], default
/// [`DEFAULT_CACHE_LIMIT`]) and evicts the oldest entry, because the cycle
/// frame changes many times per second and an unbounded cache would grow
/// forever.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HdSpriteCache {
    entries: HashMap<HdSpriteKey, HdSpriteTexture>,
    order: VecDeque<HdSpriteKey>,
    limit: usize,
    hits: u64,
    misses: u64,
}

impl Default for HdSpriteCache {
    fn default() -> Self {
        Self::new()
    }
}

impl HdSpriteCache {
    /// Empty cache with [`DEFAULT_CACHE_LIMIT`] entries.
    pub fn new() -> Self {
        Self::with_limit(DEFAULT_CACHE_LIMIT)
    }

    /// Empty cache with an explicit entry limit (at least 1).
    pub fn with_limit(limit: usize) -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
            limit: limit.max(1),
            hits: 0,
            misses: 0,
        }
    }

    /// How many recolored textures are held.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// The cache holds nothing.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Entry limit (`0` is never returned).
    pub fn limit(&self) -> usize {
        self.limit
    }

    /// Cache hits since creation (`resolve` found the texture).
    pub fn hits(&self) -> u64 {
        self.hits
    }

    /// Cache misses since creation (`resolve` had to recolor).
    pub fn misses(&self) -> u64 {
        self.misses
    }

    /// Drops every entry (the counters keep counting).
    pub fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
    }

    /// Resident bytes of the recolored textures held by the cache (RGBA8).
    ///
    /// The remaster VRAM budget (`remaster-hd.md` §R7) counts the recolor cache
    /// as part of the working set: the cache is bounded by [`Self::limit`], so
    /// this is bounded too.
    pub fn bytes(&self) -> usize {
        self.entries
            .values()
            .map(|texture| texture.pixels().len())
            .sum()
    }

    /// A cached texture, if the key is present.
    pub fn get(&self, key: &HdSpriteKey) -> Option<&HdSpriteTexture> {
        self.entries.get(key)
    }

    /// The recolored texture of `key`, recoloring `map` on a miss.
    pub fn resolve(
        &mut self,
        key: HdSpriteKey,
        map: &HdIndexMap,
        lut: &IndexPaletteLut,
    ) -> &HdSpriteTexture {
        if self.entries.contains_key(&key) {
            self.hits += 1;
        } else {
            self.misses += 1;
            let texture = HdSpriteTexture::from_index_map(map, lut);
            self.insert(key, texture);
        }

        self.entries
            .get(&key)
            .expect("the entry was just returned or inserted")
    }

    fn insert(&mut self, key: HdSpriteKey, texture: HdSpriteTexture) {
        while self.entries.len() >= self.limit {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };

            self.entries.remove(&oldest);
        }

        self.order.push_back(key);
        self.entries.insert(key, texture);
    }
}
