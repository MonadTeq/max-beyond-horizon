//! Sounds of the **selected** unit — `SoundManager::PlaySfx(unit, Unit::SfxType)`.
//!
//! # Oracle
//!
//! Every unit sound of the C++ port is played for `GameManager_SelectedUnit` only:
//!
//! * `GameManager_MenuUnitSelect` (`game_manager.cpp:7226-7239`) — `SFX_TYPE_IDLE`
//!   when the unit is selected, or `SFX_TYPE_BUILDING` for a selected unit that is
//!   already working (`ORDER_BUILD` + `BUILD_IN_PROGRESS`/`EXECUTING_ORDER`,
//!   `ORDER_CLEAR` + `IN_PROGRESS`, `ORDER_POWER_ON` + `EXECUTING_ORDER`);
//! * `UnitInfo::Move` (`unitinfo.cpp:1749-1758`) — `SFX_TYPE_DRIVE` while the route
//!   has steps left and `speed > 0`, `SFX_TYPE_STOP` on the last step (the same pair
//!   for aircraft: `airpath.cpp:215`/`:266`);
//! * `UnitInfo::MoveFinished` (`unitinfo.cpp:3654-3660`) — `SFX_TYPE_IDLE` when the
//!   route ends (arrival, cancellation, emergency stop);
//! * `UnitsManager_ProcessOrderBuild` (`units_manager.cpp:2856-2872`) —
//!   `SFX_TYPE_BUILDING` while a selected builder is in `ORDER_STATE_BUILD_IN_PROGRESS`;
//! * `ORDER_STATE_ATTACK_BEGINNING` (`units_manager.cpp:2817-2822`) —
//!   `SFX_TYPE_TURRET` when the selected unit starts aiming.
//!
//! `idle`, `drive`, `stop` and `building` are **persistent** sounds in `SC_UNITS`
//! (`sfx_types`: `persistent = true`): `SoundManager::PlaySfx`
//! (`sound_manager.cpp:429-435`) starts the job only when `UnitInfo::SetSfxType(sound)`
//! reports a change, and it never plays a **default** persistent sound
//! (`sfx_info.is_default && !is_transient` → `FreeSfx`, no job). `turret` is transient
//! and plays on every call.
//!
//! # Port model
//!
//! [`SelectedUnitSounds`] keeps the single persistent kind of the selected unit — the
//! equivalent of `UnitInfo::sfx_type` — so the frame queue gets the clip exactly once
//! per change: the engine is never restarted, and `idle`/`drive`/`stop` never sound
//! together. The port's [`crate::audio::AudioPlayer`] plays the clip once instead of
//! starting an endless loop (it has no per-clip stop, and the M.A.X. engine samples
//! are short loops); the events, the tags and the volume are the oracle's.
//!
//! Nothing here is part of the snapshot/CRC: the state reads the simulation, never
//! writes it.

use max_core::enums::{UnitOrder, UnitOrderState, UnitType};
use max_core::game::UnitSoundKind;
use max_core::geo::Point;
use max_core::universe::StateRef;
use max_core::unit::{UnitId, UnitInfo, UnitPath};

use crate::sfx::CombatSfx;

/// The persistent (`SC_UNITS` `sfx_types.persistent`) kinds: a default sound of these
/// is freed instead of played (`sound_manager.cpp:431-435`).
const fn is_persistent(kind: UnitSoundKind) -> bool {
    matches!(
        kind,
        UnitSoundKind::Idle
            | UnitSoundKind::Drive
            | UnitSoundKind::Stop
            | UnitSoundKind::Building
    )
}

/// The persistent sound of the selected unit and the order state it was chosen at.
#[derive(Debug, Clone, Copy, Default)]
pub struct SelectedUnitSounds {
    /// The selected unit the state belongs to.
    unit: Option<UnitId>,
    /// `UnitInfo::sfx_type` — the persistent kind currently playing.
    persistent: Option<UnitSoundKind>,
    /// Last order state, to catch the `ATTACK_BEGINNING` entry (turret is transient).
    state: Option<UnitOrderState>,
}

impl SelectedUnitSounds {
    /// Drops the state — a new match/load, or no selection.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// The clips to play for this simulation tick.
    ///
    /// Call after `GameUniverse::tick`: the selected unit's current persistent kind
    /// (`idle`/`drive`/`stop`/`building`) and the entry into the aiming state.
    pub fn update(&mut self, state: StateRef<'_>, selected: Option<UnitId>) -> Vec<CombatSfx> {
        let mut out = Vec::new();

        let Some(id) = selected else {
            self.reset();
            return out;
        };
        let Some(unit) = state.unit(id) else {
            self.reset();
            return out;
        };

        let mut selection_changed = false;

        if self.unit != Some(id) {
            // `GameManager_MenuUnitSelect` (`game_manager.cpp:7143-7147`) frees the
            // previous unit's persistent sound (`PlaySfx(unit, SFX_TYPE_INVALID)`)
            // and starts the new one (`:7226-7239`): the kind is reset, so the
            // current state of the new unit is always queued once.
            self.reset();
            self.unit = Some(id);
            selection_changed = true;
        }

        // One persistent kind per tick — `UnitInfo::SetSfxType`
        // (`unitinfo.cpp:4926-4934`): `PlaySfx` starts the loop only when the kind
        // actually changes, so the engine never restarts and never doubles.
        let desired = desired_kind(unit);

        if self.persistent != Some(desired) {
            push(&mut out, unit.unit_type, desired);
            self.persistent = Some(desired);
        }

        // `SFX_TYPE_TURRET` at the transition into `ORDER_STATE_ATTACK_BEGINNING`
        // (`units_manager.cpp:2817-2822`). The turret is transient (not part of the
        // persistent kind), but it is still a transition: selecting a unit that is
        // already aiming does not replay it (the selection starts with no history).
        if !selection_changed
            && unit.state == UnitOrderState::AttackBeginning
            && self.state != Some(UnitOrderState::AttackBeginning)
        {
            push(&mut out, unit.unit_type, UnitSoundKind::Turret);
        }

        self.state = Some(unit.state);

        out
    }
}

/// The persistent kind of the selected unit — the oracle's `UnitInfo::sfx_type`.
///
/// The order matters: a routed unit is driving/stopping even when its order is
/// `ORDER_BUILD` (the builder walks to the site first), and only a unit without a
/// route can be "at work" or "at rest".
fn desired_kind(unit: &UnitInfo) -> UnitSoundKind {
    if let Some(remaining) = remaining_steps(unit) {
        // `UnitInfo::Move` (`unitinfo.cpp:1749-1758`): drive while the route has more
        // than the last step left and the unit can move, stop on the last step (and
        // when the speed is spent). The one-segment routes have the same pair
        // (`airpath.cpp:214-216`/`:265-267`).
        return if remaining > 1 && unit.speed > 0 {
            UnitSoundKind::Drive
        } else {
            UnitSoundKind::Stop
        };
    }

    // `GameManager_MenuUnitSelect` (`game_manager.cpp:7226-7237`): a selected unit
    // already at work loops `SFX_TYPE_BUILDING`; otherwise it rests and plays
    // `SFX_TYPE_IDLE` (`UnitInfo::MoveFinished`, `unitinfo.cpp:3654-3660`).
    if is_working(unit) {
        UnitSoundKind::Building
    } else {
        UnitSoundKind::Idle
    }
}

/// Route steps left, or `None` when the unit has no route.
///
/// A ground route reports its own step list (`UnitPath::remaining_steps`); the
/// one-segment air/builder routes report `1` on the segment's end cell and `2`
/// before it — the port's stand-in for `m_length != 1` (`airpath.cpp:203-216`).
fn remaining_steps(unit: &UnitInfo) -> Option<usize> {
    let path = unit.path.as_ref()?;

    match path {
        UnitPath::Ground(path) => Some(path.steps.len().saturating_sub(path.step_index as usize)),
        path => {
            let (end_x, end_y) = path.end();

            Some(if unit.grid == Point::new(end_x, end_y) {
                1
            } else {
                2
            })
        }
    }
}

/// The states in which `GameManager_MenuUnitSelect` (`game_manager.cpp:7226-7237`)
/// chooses `SFX_TYPE_BUILDING` instead of `SFX_TYPE_IDLE`.
fn is_working(unit: &UnitInfo) -> bool {
    matches!(
        (unit.orders, unit.state),
        (
            UnitOrder::Build,
            UnitOrderState::BuildInProgress | UnitOrderState::ExecutingOrder
        ) | (UnitOrder::Clear, UnitOrderState::InProgress)
            | (UnitOrder::PowerOn, UnitOrderState::ExecutingOrder)
    )
}

/// The clip for `kind`, filtered by the `PlaySfx` rule (`sound_manager.cpp:431-435`).
fn push(out: &mut Vec<CombatSfx>, unit_type: UnitType, kind: UnitSoundKind) {
    let Some(info) = crate::sfx::unit_sound(unit_type, kind) else {
        return;
    };

    if is_persistent(kind) && info.is_default {
        // A default persistent sound is freed, not played.
        return;
    }

    out.push(CombatSfx {
        tag: info.tag,
        gain: f32::from(info.volume) / 100.0,
        is_default: info.is_default,
    });
}

#[cfg(test)]
#[path = "unitsfx_tests.rs"]
mod tests;
