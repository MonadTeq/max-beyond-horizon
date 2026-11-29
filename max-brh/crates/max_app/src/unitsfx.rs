//! Sounds of the **selected** unit — `SoundManager::PlaySfx(unit, Unit::SfxType)`.
//!
//! # Oracle
//!
//! Every unit sound of the C++ port is played for `GameManager_SelectedUnit` only:
//!
//! * `UnitInfo::Move` (`unitinfo.cpp:1749-1758`) — `SFX_TYPE_DRIVE` while the route
//!   has steps left and `speed > 0`, `SFX_TYPE_STOP` on the last step (the same pair
//!   for aircraft: `airpath.cpp:215`/`:266`);
//! * `UnitsManager_ProcessOrderBuild` (`units_manager.cpp:2856-2872`) —
//!   `SFX_TYPE_BUILDING` while a selected builder is in `ORDER_STATE_BUILD_IN_PROGRESS`;
//! * `ORDER_STATE_ATTACK_BEGINNING` (`units_manager.cpp:2817-2822`) —
//!   `SFX_TYPE_TURRET` when the selected unit starts aiming.
//!
//! `drive`, `stop` and `building` are **persistent** sounds in `SC_UNITS`
//! (`sfx_types`: `persistent = true`): `SoundManager::PlaySfx`
//! (`sound_manager.cpp:429-435`) starts the job only when `UnitInfo::SetSfxType(sound)`
//! reports a change, and it never plays a **default** persistent sound
//! (`sfx_info.is_default && !is_transient` → `FreeSfx`, no job). `turret` is transient
//! and plays on every call.
//!
//! # Port model
//!
//! [`SelectedUnitSounds`] keeps the persistent kind of the selected unit and the last
//! order state, so the frame queue gets the clip exactly once per change — the same
//! "start the loop, do not restart it" behavior. The port's [`crate::audio::AudioPlayer`]
//! plays the clip once instead of starting an endless loop (it has no per-clip stop,
//! and the M.A.X. engine samples are short loops); the events, the tags and the
//! volume are the oracle's.
//!
//! Nothing here is part of the snapshot/CRC: the state reads the simulation, never
//! writes it.

use max_core::enums::{UnitOrder, UnitOrderState, UnitType};
use max_core::game::UnitSoundKind;
use max_core::universe::StateRef;
use max_core::unit::UnitId;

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
    /// Last order/state, to catch the `BUILD_IN_PROGRESS`/`ATTACK_BEGINNING` entries.
    order: Option<UnitOrder>,
    state: Option<UnitOrderState>,
}

impl SelectedUnitSounds {
    /// Drops the state — a new match/load, or no selection.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// The clips to play for this simulation tick.
    ///
    /// Call after `GameUniverse::tick`: the drives/stops of the tick and the entries
    /// into the building/aiming states of the selected unit.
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

        if self.unit != Some(id) {
            // `GameManager_MenuUnitSelect` frees the previous persistent sound
            // (`PlaySfx(unit, SFX_TYPE_INVALID)`, `game_manager.cpp:2282-2284`).
            self.reset();
            self.unit = Some(id);
        }

        // `UnitInfo::Move` (`unitinfo.cpp:1749-1758`): drive while the route has more
        // than one step left, stop on the last one and on the arrival. The air route
        // has no step list (`AirPath` is one segment, `airpath.cpp:214-216`/`:265-267`:
        // drive while `m_length != 1`, stop on the last cell crossing), so there the
        // end cell of the segment plays the role of the last step.
        let remaining = match unit.path.as_ref() {
            Some(max_core::unit::UnitPath::Ground(path)) => {
                path.steps.len().saturating_sub(path.step_index as usize)
            }
            Some(path) => {
                let (end_x, end_y) = path.end();
                if unit.grid == max_core::geo::Point::new(end_x, end_y) {
                    1
                } else {
                    2
                }
            }
            None => 0,
        };
        let desired = if unit.path.is_some() && unit.speed > 0 && remaining > 1 {
            Some(UnitSoundKind::Drive)
        } else if unit.path.is_some() {
            Some(UnitSoundKind::Stop)
        } else if self.persistent == Some(UnitSoundKind::Drive) {
            // `Path` is cleared when the last step executes — the engine stops.
            Some(UnitSoundKind::Stop)
        } else {
            self.persistent
        };

        if desired != self.persistent {
            if let Some(kind) = desired {
                push(&mut out, unit.unit_type, kind);
            }

            self.persistent = desired;
        }

        // The builder loop starts once, when the order enters the build progress
        // (`units_manager.cpp:2856-2872`).
        let building_now =
            unit.orders == UnitOrder::Build && unit.state == UnitOrderState::BuildInProgress;
        let building_before = self.order == Some(UnitOrder::Build)
            && self.state == Some(UnitOrderState::BuildInProgress);

        if building_now && !building_before {
            push(&mut out, unit.unit_type, UnitSoundKind::Building);
        }

        // `SFX_TYPE_TURRET` at the transition into `ORDER_STATE_ATTACK_BEGINNING`
        // (`units_manager.cpp:2817-2822`).
        if unit.state == UnitOrderState::AttackBeginning
            && self.state != Some(UnitOrderState::AttackBeginning)
        {
            push(&mut out, unit.unit_type, UnitSoundKind::Turret);
        }

        self.order = Some(unit.orders);
        self.state = Some(unit.state);

        out
    }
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
