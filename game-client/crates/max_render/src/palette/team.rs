//! Team colors of the palette: the team slot tables, the recolor LUT and the
//! command-slot assignment.
//!
//! Split from `palette` under HR-2.2; behaviour-neutral.

use super::*;

/// Red team colors (slots -> real indices).
pub const TEAM_RED_COLORS: [u8; 8] = [56, 57, 58, 59, 60, 61, 62, 63];
/// Green team colors.
pub const TEAM_GREEN_COLORS: [u8; 8] = [32, 33, 34, 35, 36, 37, 38, 39];
/// Blue team colors.
pub const TEAM_BLUE_COLORS: [u8; 8] = [48, 49, 50, 51, 52, 53, 54, 55];
/// Gray (neutral) team colors.
pub const TEAM_GRAY_COLORS: [u8; 8] = [255, 161, 172, 169, 216, 213, 212, 207];
/// Colors of derelict equipment.
pub const TEAM_DERELICT_COLORS: [u8; 8] = [216, 215, 214, 213, 212, 211, 210, 209];

/// Team (a set of team colors).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TeamColors {
    /// Red team (`PLAYER_TEAM_RED`).
    Red,
    /// Green team.
    Green,
    /// Blue team.
    Blue,
    /// Gray (independent) team.
    Gray,
    /// Derelict equipment.
    Derelict,
}

impl TeamColors {
    /// All sets in C++ order.
    pub const ALL: [Self; 5] = [
        Self::Red,
        Self::Green,
        Self::Blue,
        Self::Gray,
        Self::Derelict,
    ];

    /// Eight real palette indices substituted into the team slots.
    #[inline]
    pub const fn colors(self) -> [u8; 8] {
        match self {
            Self::Red => TEAM_RED_COLORS,
            Self::Green => TEAM_GREEN_COLORS,
            Self::Blue => TEAM_BLUE_COLORS,
            Self::Gray => TEAM_GRAY_COLORS,
            Self::Derelict => TEAM_DERELICT_COLORS,
        }
    }

    /// The "code" name as in C++/the reference (`red`, `green`, …).
    #[inline]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Red => "red",
            Self::Green => "green",
            Self::Blue => "blue",
            Self::Gray => "gray",
            Self::Derelict => "derelict",
        }
    }

    /// Recolor LUT of this team (`ResourceManager_BuildColorTables`).
    pub fn lut(self) -> ColorLut {
        ColorLut::for_team(self)
    }
}

/// "Palette index -> palette index" LUT: substitution of the team slots.
///
/// The construction repeats C++ verbatim: `j = 0`, `k = 32`; for `j == 8`
/// `k += 8`; then `lut[k] = colors[j & 7]`, `k += 1`, `j += 1`, while
/// `j < 24`. Result: slots 32–39 get colors 0…7, slots 48–63 — the same
/// eight colors twice (48–55 and 56–63).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorLut(pub [u8; PALETTE_SIZE]);

impl ColorLut {
    /// Identity LUT (no recolor).
    pub fn identity() -> Self {
        let mut lut = [0u8; PALETTE_SIZE];

        for (index, slot) in lut.iter_mut().enumerate() {
            *slot = index as u8;
        }

        Self(lut)
    }

    /// LUT of the team.
    pub fn for_team(team: TeamColors) -> Self {
        let colors = team.colors();
        let mut lut = Self::identity();

        let mut j = 0usize;
        let mut k = usize::from(COMMAND_SLOT_GREEN);

        while j < usize::from(COMMAND_SLOT_COUNT) {
            if j == 8 {
                k += 8;
            }

            lut.0[k] = colors[j & 7];
            k += 1;
            j += 1;
        }

        lut
    }

    /// Index after recoloring.
    #[inline]
    pub fn map(&self, index: u8) -> u8 {
        self.0[index as usize]
    }

    /// The whole table.
    #[inline]
    pub fn as_slice(&self) -> &[u8] {
        &self.0
    }

    /// The LUT changes nothing.
    pub fn is_identity(&self) -> bool {
        self.0
            .iter()
            .enumerate()
            .all(|(index, &slot)| index as u8 == slot)
    }
}

/// Palette slots that are replaced with team colors, in assignment order.
///
/// Returns 24 pairs `(slot, position of the color in the team set)`: first
/// 32–39 (`0..7`), then 48–63 (`0..7`, `0..7`).
pub fn command_slots() -> [(u8, u8); COMMAND_SLOT_COUNT as usize] {
    let mut slots = [(0u8, 0u8); COMMAND_SLOT_COUNT as usize];
    let mut j = 0usize;
    let mut k = usize::from(COMMAND_SLOT_GREEN);

    while j < usize::from(COMMAND_SLOT_COUNT) {
        if j == 8 {
            k += 8;
        }

        slots[j] = (k as u8, (j & 7) as u8);
        k += 1;
        j += 1;
    }

    slots
}
