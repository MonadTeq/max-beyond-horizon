//! The M.A.X. palette and recolor tables.
//!
//! Sources (`origins/max-original-dasm/formats/spw.md` §6, the oracle
//! `origins/max-cpp-port/src/{color.cpp,resource_manager.cpp,world.cpp}`):
//!
//! * `COLOR.PAL` — 33 536 bytes: first 256 × RGB at **6 bits** per component,
//!   then the `RGB555 -> ColorIndex` table (32 768 bytes), which the renderer does not
//!   need. The SDL port multiplies the components by 4 when setting the system palette
//!   (`Color_SetSystemPaletteEntry`), so [`Palette`] stores the 8-bit variant
//!   right away — that is exactly what rendering uses.
//! * The team (team color) slots of the palette are **32–39 and 48–63**
//!   (24 slots, the artist's "placeholders"); `ResourceManager_BuildColorTables`
//!   replaces them cyclically with the 8 colors of the team (`j & 7`), the other indices
//!   stay the identity — that is [`ColorLut`].
//! * Brightness — 7 darkening levels plus the identity for full brightness
//!   (§6.3): `rgb' = rgb * (level * 32) / 224`, index 31 is forced to 31,
//!   color matching — [`map_color`] (`Color_MapColor`, nearest search in RGB).
//!   Level 5 — shadow darkening (`Gfx_DecodeShadow`).
//! * **Palette cycles** — `World::InitColorCycles` (`world.cpp:542`) +
//!   `World::UpdateColorAnimations` (`world.cpp:190`): 11 slot ranges
//!   that rotate at 2/6/8/9/10 fps. This is the "blinking" of the beacons
//!   of buildings and of the drill indicator in the original
//!   (`origins/max-original-dasm/formats/unit-animation.md` §7.3): the sprite frames are not
//!   flipped, only the colors of the DAC slots change. The implementation is [`ColorCycles`]
//!   (the clock) + [`rotate_palette`] (the palette snapshot for a frame), see [`COLOR_CYCLES`].
//!   `dt = 0` does not move the clock, so the palette stays the initial one (the goldens do not
//!   drift).

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::buffer::Rgba;

/// Colors in the palette (`PALETTE_SIZE`).
pub const PALETTE_SIZE: usize = 256;
/// Channels per color (`PALETTE_STRIDE`).
pub const PALETTE_STRIDE: usize = 3;
/// Bytes in the palette (`256 * 3`).
pub const PALETTE_BYTES: usize = PALETTE_SIZE * PALETTE_STRIDE;
/// Full size of `COLOR.PAL`: palette (768) + RGB555 table (32 768).
pub const COLOR_PAL_FILE_SIZE: usize = PALETTE_BYTES + (1 << 15);
/// Multiplier of the 6-bit palette components to 8 bits (SDL port: `r * 4`).
pub const SIX_BIT_SCALE: u8 = 4;
/// First team slot of the palette (32–39).
pub const COMMAND_SLOT_GREEN: u8 = 32;
/// Second block of team slots (48–63).
pub const COMMAND_SLOT_BLUE: u8 = 48;
/// How many slots are replaced with team colors: 8 + 16 = 24.
pub const COMMAND_SLOT_COUNT: u8 = 24;
/// Palette index that brightness forcibly leaves equal to 31 (§6.3).
pub const FIXED_BRIGHTNESS_INDEX: u8 = 31;
/// Brightness levels in the table plus the identity level 7.
pub const BRIGHTNESS_LEVELS: usize = 8;
/// Shadow darkening level (`BrightnessColorIndexTable[5 * 256]`).
pub const SHADOW_BRIGHTNESS_LEVEL: u8 = 5;
/// "No darkening" level (identity block 15 in the C++ port).
pub const FULL_BRIGHTNESS_LEVEL: u8 = 7;

// The `palette` body is split by concern into private child modules (HR-2.2);
// their items are re-exported below, so the `crate::palette::*` paths are
// unchanged.
mod cycles;
mod team;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::cycles::{
    is_cycled_index, rotate_palette, rotate_palette_rgba, single_slot_value, turn_steps,
    ColorCycle, ColorCycles, RotateDirection, COLOR_CYCLES, SINGLE_SLOT_START,
};
pub use self::team::{
    command_slots, ColorLut, TeamColors, TEAM_BLUE_COLORS, TEAM_DERELICT_COLORS, TEAM_GRAY_COLORS,
    TEAM_GREEN_COLORS, TEAM_RED_COLORS,
};

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Palette loading error.
#[derive(Debug)]
pub enum PaletteError {
    /// The file/slice is shorter than the 768-byte palette.
    TooShort {
        /// Actual length.
        len: usize,
        /// Minimum required length.
        needed: usize,
    },
    /// The file cannot be read.
    Io {
        /// The path that was being read.
        path: PathBuf,
        /// Reason from the OS.
        source: io::Error,
    },
}

impl fmt::Display for PaletteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort { len, needed } => write!(
                f,
                "палитра слишком короткая: {len} байт (нужно минимум {needed})"
            ),
            Self::Io { path, source } => {
                write!(f, "не удалось прочитать {}: {source}", path.display())
            }
        }
    }
}

impl std::error::Error for PaletteError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Palette
// ---------------------------------------------------------------------------

/// `COLOR.PAL` palette: 256 colors, 6-bit components from the file and 8-bit
/// ones for rendering (`* 4`, as in the SDL port).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    raw: [[u8; 3]; PALETTE_SIZE],
    rgb: [[u8; 3]; PALETTE_SIZE],
}

impl Palette {
    /// Parses the beginning of `COLOR.PAL` (the first 768 bytes are needed).
    ///
    /// The full file contains another 32 768 bytes of the RGB555 table — it is checked
    /// only for the overall length and does not enter the palette.
    pub fn from_color_pal(bytes: &[u8]) -> Result<Self, PaletteError> {
        if bytes.len() < PALETTE_BYTES {
            return Err(PaletteError::TooShort {
                len: bytes.len(),
                needed: PALETTE_BYTES,
            });
        }

        let mut raw = [[0u8; 3]; PALETTE_SIZE];
        let mut rgb = [[0u8; 3]; PALETTE_SIZE];

        for index in 0..PALETTE_SIZE {
            let offset = index * PALETTE_STRIDE;
            let entry = [bytes[offset], bytes[offset + 1], bytes[offset + 2]];

            raw[index] = entry;
            rgb[index] = [
                entry[0].saturating_mul(SIX_BIT_SCALE),
                entry[1].saturating_mul(SIX_BIT_SCALE),
                entry[2].saturating_mul(SIX_BIT_SCALE),
            ];
        }

        Ok(Self { raw, rgb })
    }

    /// Reads the palette from the `COLOR.PAL` file (the first 768 bytes are needed; the full
    /// file contains the RGB555 table as well).
    pub fn load(path: impl AsRef<Path>) -> Result<Self, PaletteError> {
        let path = path.as_ref();
        let bytes = fs::read(path).map_err(|source| PaletteError::Io {
            path: path.to_path_buf(),
            source,
        })?;

        Self::from_color_pal(&bytes)
    }

    /// Pixel from the 6-bit palette (`0..=63` per channel).
    #[inline]
    pub fn raw(&self, index: u8) -> [u8; 3] {
        self.raw[index as usize]
    }

    /// Pixel from the 8-bit palette (`raw * 4`).
    #[inline]
    pub fn rgb(&self, index: u8) -> [u8; 3] {
        self.rgb[index as usize]
    }

    /// Opaque color of the palette.
    #[inline]
    pub fn rgba(&self, index: u8) -> Rgba {
        Rgba::from_rgb(self.rgb(index))
    }

    /// The whole palette as the RGBA table the terrain renderer samples.
    ///
    /// `[[r, g, b, 255]; 256]` — used to draw the palette-index terrain with
    /// the **animated** palette snapshot (the original rotates the system
    /// palette slots 96–127, which is what animates water).
    pub fn rgba_table(&self) -> [[u8; 4]; PALETTE_SIZE] {
        let mut table = [[0_u8, 0, 0, 255]; PALETTE_SIZE];

        for (index, slot) in table.iter_mut().enumerate() {
            let rgb = self.rgb(index as u8);
            *slot = [rgb[0], rgb[1], rgb[2], 255];
        }

        table
    }

    /// Palette color with the given alpha.
    #[inline]
    pub fn rgba_with_alpha(&self, index: u8, alpha: u8) -> Rgba {
        let rgb = self.rgb(index);

        Rgba::from_rgba([rgb[0], rgb[1], rgb[2], alpha])
    }

    /// Raw 6-bit components of the whole palette (for [`BrightnessLut`]).
    #[inline]
    pub fn raw_entries(&self) -> &[[u8; 3]; PALETTE_SIZE] {
        &self.raw
    }

    /// 8-bit components of the whole palette.
    #[inline]
    pub fn entries(&self) -> &[[u8; 3]; PALETTE_SIZE] {
        &self.rgb
    }

    /// The 8-bit palette as 768 bytes (order `r, g, b`).
    pub fn to_rgb_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(PALETTE_BYTES);

        for entry in &self.rgb {
            out.extend_from_slice(entry);
        }

        out
    }

    /// The `RGB555 -> ColorIndex` table from `COLOR.PAL` (not needed by the renderer, but
    /// needed for format completeness and file size checking).
    pub fn rgb555_table(bytes: &[u8]) -> Option<&[u8]> {
        bytes.get(PALETTE_BYTES..PALETTE_BYTES + (1 << 15))
    }

    /// Palette of **8-bit** components (the system palette of the game).
    ///
    /// The original keeps the DAC at 6 bits: `Color_SetSystemPaletteEntry` receives
    /// values already divided by 4 (`world.cpp:330`), and the SDL port multiplies
    /// them by 4 when setting. Therefore here the components are truncated to 6 bits
    /// (`rgb & 0xFC`), as in the rest of the port: `raw = rgb / 4`.
    pub fn from_rgb8(bytes: &[u8]) -> Result<Self, PaletteError> {
        if bytes.len() < PALETTE_BYTES {
            return Err(PaletteError::TooShort {
                len: bytes.len(),
                needed: PALETTE_BYTES,
            });
        }

        let mut raw = [[0u8; 3]; PALETTE_SIZE];
        let mut rgb = [[0u8; 3]; PALETTE_SIZE];

        for index in 0..PALETTE_SIZE {
            let offset = index * PALETTE_STRIDE;
            let entry = [bytes[offset], bytes[offset + 1], bytes[offset + 2]];
            let raw_entry = [
                entry[0] / SIX_BIT_SCALE,
                entry[1] / SIX_BIT_SCALE,
                entry[2] / SIX_BIT_SCALE,
            ];

            raw[index] = raw_entry;
            rgb[index] = [
                raw_entry[0].saturating_mul(SIX_BIT_SCALE),
                raw_entry[1].saturating_mul(SIX_BIT_SCALE),
                raw_entry[2].saturating_mul(SIX_BIT_SCALE),
            ];
        }

        Ok(Self { raw, rgb })
    }

    /// Palette snapshot with the palette cycles applied ([`rotate_palette`]).
    pub fn rotated(&self, cycles: &ColorCycles) -> Self {
        rotate_palette(self, cycles)
    }
}

// ---------------------------------------------------------------------------
// Brightness
// ---------------------------------------------------------------------------

/// Nearest palette color search — `Color_MapColor` (`color.cpp`).
///
/// `full_scan = false` excludes the index ranges 9–31 and 96–127: they
/// are reserved for service/team colors, and the original does not
/// use them when matching. The distance is the sum of squared RGB differences,
/// the comparison is strict (the first minimum wins), an exact match
/// stops the search.
pub fn map_color(palette: &[[u8; 3]; PALETTE_SIZE], r: u8, g: u8, b: u8, full_scan: bool) -> u8 {
    let mut color_index = 0u8;
    let mut best_distance = u32::MAX;

    for (index, entry) in palette.iter().enumerate() {
        if !full_scan && ((9..=31).contains(&index) || (96..=127).contains(&index)) {
            continue;
        }

        let dr = i32::from(entry[0]) - i32::from(r);
        let dg = i32::from(entry[1]) - i32::from(g);
        let db = i32::from(entry[2]) - i32::from(b);
        let distance = (dr * dr + dg * dg + db * db) as u32;

        if distance < best_distance {
            best_distance = distance;
            color_index = index as u8;

            if distance == 0 {
                break;
            }
        }
    }

    color_index
}

/// Brightness tables (§6.3): 8 levels, each an "index -> index" LUT.
///
/// Levels 0–6 are built by the formula `rgb' = rgb * (level * 32) / 224` over
/// the **6-bit** palette (like `World::ApplyPaletteAndTints`), index 31
/// is forcibly kept 31. Level 7 — the identity (full brightness;
/// in the C++ port this is block 15 of the table, filled with identity values).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrightnessLut {
    levels: [[u8; PALETTE_SIZE]; BRIGHTNESS_LEVELS],
}

impl BrightnessLut {
    /// Builds the tables from the palette (`WindowManager_ColorPalette`).
    pub fn build(palette: &Palette) -> Self {
        let raw = palette.raw_entries();
        let mut levels = [[0u8; PALETTE_SIZE]; BRIGHTNESS_LEVELS];

        for (level, table) in levels.iter_mut().enumerate().take(BRIGHTNESS_LEVELS - 1) {
            let factor = level as u32 * 32;

            for (index, slot) in table.iter_mut().enumerate() {
                if index == usize::from(FIXED_BRIGHTNESS_INDEX) {
                    *slot = FIXED_BRIGHTNESS_INDEX;
                    continue;
                }

                let entry = raw[index];
                let r = (u32::from(entry[0]) * factor / (7 * 32)) as u8;
                let g = (u32::from(entry[1]) * factor / (7 * 32)) as u8;
                let b = (u32::from(entry[2]) * factor / (7 * 32)) as u8;

                *slot = map_color(raw, r, g, b, false);
            }
        }

        // The full brightness level — identity.
        for (index, slot) in levels[BRIGHTNESS_LEVELS - 1].iter_mut().enumerate() {
            *slot = index as u8;
        }

        Self { levels }
    }

    /// LUT of level `level` (values above 7 are clamped to 7).
    #[inline]
    pub fn level(&self, level: u8) -> &[u8; PALETTE_SIZE] {
        &self.levels[usize::from(level.min(7))]
    }

    /// Index after applying brightness.
    #[inline]
    pub fn map(&self, level: u8, index: u8) -> u8 {
        self.level(level)[index as usize]
    }

    /// Full brightness level.
    pub fn full(&self) -> &[u8; PALETTE_SIZE] {
        self.level(FULL_BRIGHTNESS_LEVEL)
    }
}

#[cfg(test)]
#[path = "palette_tests.rs"]
mod tests;
