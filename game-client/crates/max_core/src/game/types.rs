//! Public event and order data types of the game state.
//! Split from `game` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Order data that is not in `UnitInfo`
// ---------------------------------------------------------------------------

/// Order runtime data that C++ stores in `UnitInfo`, but V70 — as one
/// `target_grid` field (state-model §3.9, §7.6).
///
/// `move_to` and `fire_on` are different fields in C++ (`move_to_grid_x/y`,
/// `fire_on_grid_x/y`), while V70 stores one `Point`. Therefore they live in
/// a parallel [`GameState`] table; `UnitInfo::target_grid` mirrors
/// `move_to` (that is the field's semantics in the save).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OrderData {
    /// `UnitInfo::move_to_grid_*`.
    pub move_to: Point,
    /// `UnitInfo::fire_on_grid_*`.
    pub fire_on: Point,
}

/// A live attack — C++ `UnitsManager_LiveAttacks` (number → target list).
///
/// In C++ this is `std::unordered_map<uint32_t, SmartList<UnitInfo>>`; iteration over
/// the map is not performed (only lookup by number), so determinism does not
/// suffer. In Rust — a `Vec` with linear search: there are few attack numbers, and the
/// insertion order of targets is preserved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveAttack {
    /// Attack number (`live_attack`).
    pub id: u32,
    /// Pinned targets (`pin_count` is already incremented).
    pub targets: Vec<UnitId>,
}

/// Which unit sound to play — C++ `Unit::SfxType`
/// (`unit.hpp:49-68`).
///
/// The movement/work kinds are listed for the client's `SoundManager::PlaySfx(unit, …)`
/// calls that the oracle makes for the **selected** unit only
/// (`UnitInfo::Move`, `units_manager.cpp:2821/2871`); they are chosen by the
/// presentation layer from the unit's state, so the simulation never pushes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitSoundKind {
    /// `SFX_TYPE_IDLE` — the engine at rest (`UnitInfo::MoveFinished`).
    Idle,
    /// `SFX_TYPE_DRIVE` — `UnitInfo::Move` while the route has steps left
    /// (`unitinfo.cpp:1749-1753`; `airpath.cpp:215`).
    Drive,
    /// `SFX_TYPE_STOP` — the last step of a route (`unitinfo.cpp:1755-1756`;
    /// `airpath.cpp:266`).
    Stop,
    /// `SFX_TYPE_BUILDING` — a builder in `ORDER_STATE_BUILD_IN_PROGRESS`
    /// (`units_manager.cpp:2870-2872`).
    Building,
    /// `SFX_TYPE_TURRET` — the turret starts aiming (`ORDER_STATE_ATTACK_BEGINNING`,
    /// `units_manager.cpp:2820-2822`).
    Turret,
    /// `SFX_TYPE_FIRE` — `UnitInfo::PrepareFire` (`unitinfo.cpp:4725`).
    Fire,
    /// `SFX_TYPE_HIT` — a hit on a live target (`units_manager.cpp:3922`).
    Hit,
    /// `SFX_TYPE_EXPLOAD` — the explosion of a destroyed unit (`units_manager.cpp:3929`).
    Explode,
}

/// One combat sound event: who and which `SfxType`.
///
/// The `*.SPW` resource and volume are chosen on the client by the `SC_UNITS` table
/// (`SoundManager::PlaySfx(UnitInfo*, Unit::SfxType)`,
/// `sound_manager.cpp:413-490`): the simulation must remain free of references to
/// resources (DESIGN §6.1), so the event carries only the unit id, its position and
/// the sound type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitSound {
    /// The unit whose sound plays (`PlaySfx(unit, …)`).
    pub unit: UnitId,
    /// Unit type at event time (`unit->GetUnitType()`): the client picks the sound
    /// from `SC_UNITS` by it, even if the unit is already destroyed when read.
    pub unit_type: crate::enums::UnitType,
    /// Unit cell at event time — `job->grid_x/grid_y = unit->grid_x/grid_y`
    /// (`sound_manager.cpp:465-466`), the source of the positional volume
    /// (`GetDistanceAttenuation`, `:483-484`). Captured here because the unit may be
    /// gone by the time the client drains the queue (explosions).
    pub grid: crate::geo::Point,
    /// Sound type.
    pub kind: UnitSoundKind,
}

/// A successful sabotage action — `UnitsManager_CaptureUnit`/`UnitsManager_DisableUnit`
/// (`units_manager.cpp:4339-4488`).
///
/// The oracle reports it with `GameManager_NotifyEvent` (`game_manager.cpp:3489-3501`):
/// the attacker's player sees «%s has been captured!» / «%s has been disabled!», the
/// victim sees «Enemy unit captured.» / «Enemy unit disabled for %i turns.», each with
/// its `V_M*` voice. Both sides are carried in the report, so the client can pick the
/// right message without a team lookup; the report is a UI event and never part of the
/// snapshot/CRC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SabotageReport {
    /// The saboteur's team (`parent->team`).
    pub attacker: crate::team::TeamId,
    /// The victim team (`unit->team`).
    pub team: crate::team::TeamId,
    /// The victim's type at the moment of the action (`GetUnitType`).
    pub unit_type: crate::enums::UnitType,
    /// `true` — captured, `false` — disabled.
    pub captured: bool,
    /// `disabled_turns_remaining` of a disable (`turns_disabled`,
    /// `units_manager.cpp:4401-4413`).
    pub turns: u8,
}

/// What `UnitInfo::AttackUnit` asks the local client to announce
/// (`GameManager_NotifyEvent(unit, 1)`, `game_manager.cpp:3473-3487`;
/// `unitinfo.cpp:1594-1610`).
///
/// The oracle has two independent notices:
///
/// * the **victim's** client — `%s under attack!` (`_(fd20)`) while the target
///   survives and `%s has been destroyed!` (`_(73cc)`) once its `hits` reach zero
///   (`:3474`, `:1594-1597`). The text carries « Press F1.» while the unit is still
///   known (`:3518-3520`).
/// * a **third-party** client — `Enemy %s at [%i,%i] destroyed.`
///   (`_(e6d7)`/`_(2962)`/`_(01c2)`, `:1599-1609`) when the destroyed enemy is
///   visible to the local player. Coordinates are 1-based in the text.
///
/// The notification is a UI report: it never enters the snapshot/CRC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombatNoticeKind {
    /// The local player's unit was hit and survived — `%s under attack!`.
    OwnUnderAttack,
    /// The local player's unit was destroyed — `%s has been destroyed!`.
    OwnDestroyed,
    /// An enemy visible to the local player was destroyed —
    /// `Enemy %s at [x,y] destroyed.`
    EnemyDestroyed,
}

/// One combat notification of the local client — the `GameManager_NotifyEvent`
/// report of `UnitInfo::AttackUnit` (`unitinfo.cpp:1594-1610`).
///
/// Carries the type/cell at the moment of the hit, so the client can draw the
/// message even after `UnitsManager_DestroyUnit` removed the unit. A UI report,
/// never part of the snapshot/CRC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CombatNotice {
    /// Which of the oracle's notices this hit produces.
    pub kind: CombatNoticeKind,
    /// The attacked unit at the moment of the hit (`GetUnitType`).
    pub unit_type: crate::enums::UnitType,
    /// The attacked unit's cell at the moment of the hit.
    pub grid: crate::geo::Point,
    /// The attacked unit's id (the F1 target of the oracle); `None` when the unit
    /// was already gone.
    pub unit: Option<UnitId>,
}

/// A failed sabotage action — the failure branches of
/// `UnitsManager_AttemptStealthAction` (`units_manager.cpp:4287-4332`).
///
/// Unlike a success, the oracle reports the failure to the sides differently:
///
/// * the target is already `ORDER_DISABLE` — the saboteur's client only, with a
///   message and **no** voice (`:4287-4299`);
/// * the target was not disabled — the action is revealed: the victim's client gets
///   «Attempt to capture/disable %s!» + `V_M012` (`GameManager_NotifyEvent(parent,
///   4 | 5)`, `game_manager.cpp:3503-3515`), the saboteur's client gets «Unable to
///   capture/disable enemy unit.» + `V_M007` (`units_manager.cpp:4316-4327`).
///
/// Both sides are carried in the report, so the client picks the right message by its
/// own player team; a third party hears nothing. A UI report and never part of the
/// snapshot/CRC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SabotageFailureReport {
    /// The saboteur's team (`unit->team`).
    pub attacker: crate::team::TeamId,
    /// The victim team (`parent->team`).
    pub team: crate::team::TeamId,
    /// The victim's type at the moment of the action (`GetUnitType`).
    pub unit_type: crate::enums::UnitType,
    /// `true` — the attempt was a capture (`ORDER_AWAIT_STEAL_UNIT`), `false` — a
    /// disable.
    pub captured: bool,
    /// The target was already disabled (`parent->GetOrder() == ORDER_DISABLE`):
    /// only the saboteur is told, without a voice (`units_manager.cpp:4287-4299`).
    pub already_disabled: bool,
}
