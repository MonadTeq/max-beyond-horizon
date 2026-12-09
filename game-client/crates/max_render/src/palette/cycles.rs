//! Palette cycles: the rotating slot ranges of `World::InitColorCycles`, the
//! cycle clock and the rotated palette snapshots.
//!
//! Split from `palette` under HR-2.2; behaviour-neutral.

use super::*;

/// Rotation direction of a palette range (`ColorCycleData::rotate_direction`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RotateDirection {
    /// `0` — "left": the slot `start` moves to `end`, the others shift
    /// by one toward the beginning (`memmove(&start[3], start, …)` in C++).
    Left,
    /// `1` — "right": the slot `end` moves to `start`.
    Right,
}

/// One palette cycle — a verbatim port of `ColorCycleData` (`world.hpp:44`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorCycle {
    /// First slot of the range (inclusive).
    pub start_index: u8,
    /// Last slot of the range (inclusive).
    pub end_index: u8,
    /// Rotation direction.
    pub direction: RotateDirection,
    /// Milliseconds between steps (`TIMER_FPS_TO_MS(fps) = 1000 / fps`).
    pub step_ms: u32,
}

// A cycle always spans at least one slot (`end >= start`); an `is_empty`
// accessor would be meaningless, so the paired-len lint is allowed here.
#[allow(clippy::len_without_is_empty)]
impl ColorCycle {
    /// How many slots are in the range (`end - start + 1`).
    pub const fn len(self) -> usize {
        self.end_index as usize - self.start_index as usize + 1
    }

    /// Single slot (`end == start`): C++ rotates only its green channel.
    pub const fn is_single_slot(self) -> bool {
        self.start_index == self.end_index
    }
}

/// The original's cycles — a row-by-row port of `World::InitColorCycles`
/// (`origins/max-cpp-port/src/world.cpp:542-557`).
///
/// `TIMER_FPS_TO_MS(fps) = 1000 / fps`: 9 fps → 111 ms, 6 fps → 166 ms,
/// 2 fps → 500 ms, 8 fps → 125 ms, 10 fps → 100 ms. The mine beacons use
/// the range 13–16 @6 fps (yellow → orange → red → orange,
/// full cycle 4 × 166.7 = 666.7 ms), the drill indicator — 21–24 @6 fps
/// (`unit-animation.md` §7.3).
pub const COLOR_CYCLES: [ColorCycle; 11] = [
    ColorCycle {
        start_index: 9,
        end_index: 12,
        direction: RotateDirection::Left,
        step_ms: 1000 / 9,
    },
    ColorCycle {
        start_index: 13,
        end_index: 16,
        direction: RotateDirection::Right,
        step_ms: 1000 / 6,
    },
    ColorCycle {
        start_index: 17,
        end_index: 20,
        direction: RotateDirection::Right,
        step_ms: 1000 / 9,
    },
    ColorCycle {
        start_index: 21,
        end_index: 24,
        direction: RotateDirection::Right,
        step_ms: 1000 / 6,
    },
    ColorCycle {
        start_index: 25,
        end_index: 30,
        direction: RotateDirection::Right,
        step_ms: 1000 / 2,
    },
    ColorCycle {
        start_index: 31,
        end_index: 31,
        direction: RotateDirection::Right,
        step_ms: 1000 / 6,
    },
    ColorCycle {
        start_index: 96,
        end_index: 102,
        direction: RotateDirection::Right,
        step_ms: 1000 / 8,
    },
    ColorCycle {
        start_index: 103,
        end_index: 109,
        direction: RotateDirection::Right,
        step_ms: 1000 / 8,
    },
    ColorCycle {
        start_index: 110,
        end_index: 116,
        direction: RotateDirection::Right,
        step_ms: 1000 / 10,
    },
    ColorCycle {
        start_index: 117,
        end_index: 122,
        direction: RotateDirection::Right,
        step_ms: 1000 / 6,
    },
    ColorCycle {
        start_index: 123,
        end_index: 127,
        direction: RotateDirection::Right,
        step_ms: 1000 / 6,
    },
];

/// Rotates the palette cycles over an **8-bit RGBA** table (terrain).
///
/// The terrain keeps its `.WRL` palette at full 8-bit precision, so rotating it
/// through the 6-bit system palette would darken every slot by up to 3 on the
/// first animated frame. This variant applies the same ranges, direction and
/// step counts directly to the 8-bit entries; single slot 31 rotates its green
/// channel like the original.
pub fn rotate_palette_rgba(
    palette: &[[u8; 4]; PALETTE_SIZE],
    cycles: &ColorCycles,
) -> [[u8; 4]; PALETTE_SIZE] {
    let mut out = *palette;

    for (index, cycle) in COLOR_CYCLES.iter().enumerate() {
        let steps = cycles.steps[index];

        if steps == 0 {
            continue;
        }

        let start = usize::from(cycle.start_index);
        let end = usize::from(cycle.end_index);

        if cycle.is_single_slot() {
            out[start][1] = single_slot_value(steps).saturating_mul(SIX_BIT_SCALE);

            continue;
        }

        let shift = (steps % cycle.len() as u64) as usize;

        if shift == 0 {
            continue;
        }

        let mut range: Vec<[u8; 4]> = out[start..=end].to_vec();

        match cycle.direction {
            RotateDirection::Right => range.rotate_right(shift),
            RotateDirection::Left => range.rotate_left(shift),
        }

        out[start..=end].copy_from_slice(&range);
    }

    out
}

/// `true` when `index` lies in any palette-cycle range.
///
/// The original rotates these system-palette slots every few frames; any
/// paletted surface that uses them (water is 96–127) must be redrawn from the
/// rotated snapshot to animate.
pub fn is_cycled_index(index: u8) -> bool {
    COLOR_CYCLES
        .iter()
        .any(|cycle| index >= cycle.start_index && index <= cycle.end_index)
}

/// First value of the green channel of single slot 31 (`m_color_cycle_step`).
pub const SINGLE_SLOT_START: u8 = 63;

/// Value of the green channel of slot 31 after `steps` steps.
///
/// C++ (`world.cpp:222-231`): `if (step <= 7) step = 63; else step /= 2;`
/// starting from `m_color_cycle_step = 63` (the `World` constructor). The series:
/// `63 → 31 → 15 → 7 → 63 → …`.
pub fn single_slot_value(steps: u64) -> u8 {
    let mut value = SINGLE_SLOT_START;

    for _ in 0..(steps % 4) {
        value = if value <= 7 {
            SINGLE_SLOT_START
        } else {
            value / 2
        };
    }

    value
}

/// Palette cycle clock (render-only; not part of the snapshot/CRC).
///
/// C++ keeps a `time_stamp` per cycle and rotates the range when
/// `current_time - time_stamp >= time_limit` (`world.cpp:195-239`). Here
/// `dt` accumulates per cycle and as many steps are performed as periods
/// fit into the accumulated time — the same rate without accumulating rounding
/// error. `dt = 0` (QA/headless) does not move the clock: [`ColorCycles::step_counts`]
/// stay zero, the palette — the initial one.
#[derive(Debug, Clone, PartialEq)]
pub struct ColorCycles {
    elapsed_ms: [f64; COLOR_CYCLES.len()],
    steps: [u64; COLOR_CYCLES.len()],
}

impl Default for ColorCycles {
    fn default() -> Self {
        Self::new()
    }
}

impl ColorCycles {
    /// Clock in the initial state (all counters zero).
    pub fn new() -> Self {
        Self {
            elapsed_ms: [0.0; COLOR_CYCLES.len()],
            steps: [0; COLOR_CYCLES.len()],
        }
    }

    /// Resets the clock (`dt = 0`): the palette is the initial one again.
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Advances the clock by `dt_seconds`; `true` if at least one cycle stepped.
    pub fn advance(&mut self, dt_seconds: f32) -> bool {
        let milliseconds = f64::from(dt_seconds.max(0.0)) * 1000.0;

        if !(milliseconds > 0.0) {
            return false;
        }

        let mut advanced = false;

        for (index, cycle) in COLOR_CYCLES.iter().enumerate() {
            self.elapsed_ms[index] += milliseconds;

            while self.elapsed_ms[index] >= f64::from(cycle.step_ms) {
                self.elapsed_ms[index] -= f64::from(cycle.step_ms);
                self.steps[index] = self.steps[index].wrapping_add(1);
                advanced = true;
            }
        }

        advanced
    }

    /// How many steps each cycle made (index — [`COLOR_CYCLES`]).
    pub fn step_counts(&self) -> &[u64; COLOR_CYCLES.len()] {
        &self.steps
    }

    /// The step counts by value — the *cycle frame* of the palette.
    ///
    /// [`rotate_palette`] depends only on `steps` (not on the sub-step
    /// `elapsed_ms`), so this array is a complete, hashable identity of the
    /// palette snapshot (used as a cache key by `max_render::hd_sprites`).
    pub fn step_signature(&self) -> [u64; COLOR_CYCLES.len()] {
        self.steps
    }

    /// Clock placed exactly at `steps` (the inverse of [`Self::step_signature`]).
    ///
    /// A render cache stores the step signature and rebuilds the same palette
    /// snapshot from it: the elapsed time inside the current step is irrelevant
    /// to the picture.
    pub fn from_step_counts(steps: &[u64; COLOR_CYCLES.len()]) -> Self {
        Self {
            elapsed_ms: [0.0; COLOR_CYCLES.len()],
            steps: *steps,
        }
    }

    /// No cycle moved (the palette equals the initial one).
    pub fn is_static(&self) -> bool {
        self.steps.iter().all(|&steps| steps == 0)
    }
}

/// Palette-cycle step counts of a lockstep turn — the palette phase of a turn.
///
/// The two clients of a match draw the same turn with independent frame counts
/// (one plays while the other waits at the barrier), so a palette phase derived
/// from local frame time paints the same water and mine differently on them
/// (measured: 96 % of the map pixels). The turn counter is the clock both
/// clients share, so every cycle advances exactly **one step per turn**: the
/// phase of a turn is identical on every client, and the picture stays alive
/// from turn to turn.
pub fn turn_steps(turn: i32) -> [u64; COLOR_CYCLES.len()] {
    [turn.max(0) as u64; COLOR_CYCLES.len()]
}

/// Palette snapshot with the ranges rotated — a port of `UpdateColorAnimations`.
///
/// The 6-bit palette rotates (`WindowManager_ColorPalette`), the 8-bit
/// components are recomputed as `raw * 4` (`Color_SetSystemPaletteEntry`).
pub fn rotate_palette(palette: &Palette, cycles: &ColorCycles) -> Palette {
    let mut raw = palette.raw;

    for (index, cycle) in COLOR_CYCLES.iter().enumerate() {
        let steps = cycles.steps[index];

        if steps == 0 {
            continue;
        }

        let start = usize::from(cycle.start_index);
        let end = usize::from(cycle.end_index);

        if cycle.is_single_slot() {
            raw[start][1] = single_slot_value(steps);
            continue;
        }

        let len = cycle.len();
        let shift = (steps % len as u64) as usize;

        if shift == 0 {
            continue;
        }

        let mut range: Vec<[u8; 3]> = raw[start..=end].to_vec();

        match cycle.direction {
            // Right: the slot `end` moves to `start`.
            RotateDirection::Right => range.rotate_right(shift),
            // Left: the slot `start` moves to `end`.
            RotateDirection::Left => range.rotate_left(shift),
        }

        raw[start..=end].copy_from_slice(&range);
    }

    let mut rgb = [[0u8; 3]; PALETTE_SIZE];

    for (index, entry) in raw.iter().enumerate() {
        rgb[index] = [
            entry[0].saturating_mul(SIX_BIT_SCALE),
            entry[1].saturating_mul(SIX_BIT_SCALE),
            entry[2].saturating_mul(SIX_BIT_SCALE),
        ];
    }

    Palette { raw, rgb }
}
