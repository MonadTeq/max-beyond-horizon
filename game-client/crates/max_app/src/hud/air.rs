//! Air-unit hover and attack helpers of the HUD cursor.
//!
//! Split from `hud` under HR-2.2; behaviour-neutral.

use super::*;

/// C++ branch "the unit is not ready for orders" (`game_manager.cpp:4305-4338`):
/// a moving (`ORDER_MOVE`/`MOVE_TO_UNIT`/`MOVE_TO_ATTACK` outside
/// `EXECUTING_ORDER`), firing, exploding, disabled, loading or scaling aircraft
/// is served by `CURSOR_FRIEND`/`CURSOR_UNIT_NO_GO` and must not receive a new
/// air order.
pub(crate) fn air_ready_for_orders(aircraft: &UnitInfo) -> bool {
    !matches!(
        aircraft.orders,
        UnitOrder::Fire
            | UnitOrder::Explode
            | UnitOrder::Disable
            | UnitOrder::AwaitDisableUnit
            | UnitOrder::AwaitStealUnit
            | UnitOrder::Load
            | UnitOrder::AwaitScaling
    ) && aircraft.state != UnitOrderState::Destroy
        && !(matches!(
            aircraft.orders,
            UnitOrder::Move | UnitOrder::MoveToUnit | UnitOrder::MoveToAttack
        ) && aircraft.state != UnitOrderState::ExecutingOrder)
}

/// Common body of [`air_attacks_foreign_unit`] and
/// [`air_move_over_foreign_unit`]: the aircraft is ready for a click order and
/// the clicked unit is a visible foreign unit.
pub(crate) fn air_foreign_click_target<'a>(
    state: StateRef<'a>,
    selected: UnitId,
    clicked: UnitId,
) -> Option<(&'a UnitInfo, &'a UnitInfo)> {
    let aircraft = state.unit(selected)?;
    let other = state.unit(clicked)?;

    if !aircraft.is_air()
        || aircraft.team == other.team
        || aircraft.hits == 0
        || other.hits == 0
        || aircraft.orders == UnitOrder::Idle
        || !air_ready_for_orders(aircraft)
        || !other.is_visible_to_team(aircraft.team)
    {
        return None;
    }

    Some((aircraft, other))
}

/// A foreign cell object that an aircraft can attack by type. `CNCT_4W`
/// (`Connector`) and the `GROUND_COVER` terrain objects (`ROAD`/`BRIDGE`/
/// `WTRPLTFM`) stay hover cells, exactly as the C++ cursor excludes them from
/// the military branch (`game_manager.cpp:4371-4372`); mines are units.
pub(crate) fn air_attack_candidate(other: &UnitInfo) -> bool {
    other.unit_type != UnitType::Connector
        && (other.flags & unit_flags::GROUND_COVER == 0
            || matches!(other.unit_type, UnitType::LandMine | UnitType::SeaMine))
}

/// Whether an LMB on the **foreign** unit `clicked` is an **attack** with the
/// aircraft `selected` — the owner rule for armed aircraft.
///
/// "Combat vs non-combat" is the `ATTRIB_ATTACK` attribute (the canonical
/// `object-classifier.md` criterion): C++ copies it into `UnitInfo::weapon`
/// (`weapon = 2` when `GetAttribute(ATTRIB_ATTACK) != 0`, `unitinfo.cpp:304-308`).
/// An armed aircraft (`weapon == 2`) over a visible foreign unit is an attack by
/// default: `CURSOR_ENEMY` when the target is within `ATTRIB_RANGE`,
/// `ORDER_MOVE_TO_ATTACK`/`CURSOR_FAR_TARGET` otherwise
/// (`GameManager_GetWindowCursor`, `game_manager.cpp:4366-4382`; `GameManager_
/// GetMilitaryCursor`, `:6150-6227`).
///
/// `Manual` — the `disabled_reaction_fire` toggle of
/// `UnitsManager_Popup_OnClick_Manual` (`units_manager.cpp:532-541`; item
/// `_(b0b9)` "Manual", status `_(c35e)` "Reaction Fire Off", `game_manager.cpp:
/// 7634-7636`) — is the hover escape: with reaction fire off the click stays a
/// move and the aircraft parks above the enemy. This is a deliberate divergence
/// from the raw C++ air arm (`:4441-4464`), which yields `CURSOR_UNIT_GO`
/// whenever no **valid** attack target is present; the owner's rule uses the
/// combat flag instead. Non-combat aircraft (`weapon == 0`) never attack.
///
/// Only the input routing changes — the simulation, the snapshot and the CRC are
/// untouched.
pub fn air_attacks_foreign_unit(state: StateRef<'_>, selected: UnitId, clicked: UnitId) -> bool {
    let Some((aircraft, other)) = air_foreign_click_target(state, selected, clicked) else {
        return false;
    };

    aircraft.weapon == 2 && !aircraft.disabled_reaction_fire && air_attack_candidate(other)
}

/// Whether an LMB on the **foreign** unit `clicked` moves the aircraft
/// `selected` onto that unit's cell — the aircraft hovers above it.
///
/// Oracle `GameManager_GetWindowCursor` (`game_manager.cpp:4434-4465`): the
/// `MOBILE_AIR_UNIT` branch is reached with `team_unit == nullptr` (there is no
/// own `SELECTABLE` unit in the cell — an own one is routed separately, see
/// [`air_move_over_own_unit`]) and after the military-cursor block
/// (`:4366-4382`) took every valid attack target away. The air branch then
/// yields `CURSOR_UNIT_GO`, and LMB gives `GameManager_SetUnitOrder(ORDER_MOVE,
/// ORDER_STATE_INIT, …)` (`:6892-6898`). `Access_IsAccessible` never blocks an
/// aircraft with a ground/sea unit: the class check compares air vs air only
/// (`access.cpp:131-137`, `AccessModifier_SameClassBlocks`), and `Paths_GetAirPath`
/// is a straight segment without obstacle avoidance (`paths.cpp:97`) — so the
/// air/ground stack of a hovering aircraft above a unit is legal.
///
/// The owner rule narrows this to **non-combat** aircraft (`weapon == 0`), to a
/// `Manual` armed aircraft (`disabled_reaction_fire`, see
/// [`air_attacks_foreign_unit`]) and to terrain objects (`Connector`,
/// `GROUND_COVER`). An armed aircraft in the default mode attacks instead.
///
/// `ORDER_IDLE` — the aircraft sits in a container and
/// `GameManager_GetAirUnitCursor` (`:4362`, `:5937-5962`) handles the click
/// (`CURSOR_ACTIVATE`/`CURSOR_FRIEND`, never a move). A fogged foreign unit
/// keeps the port's documented attack simplification: C++ `Access_GetEnemyUnit`
/// does not see it, while [`unit_at_screen`] does — the caller's attack branch
/// stays in charge there.
pub fn air_move_over_foreign_unit(state: StateRef<'_>, selected: UnitId, clicked: UnitId) -> bool {
    air_foreign_click_target(state, selected, clicked).is_some()
        && !air_attacks_foreign_unit(state, selected, clicked)
}

/// Whether the aircraft `aircraft` may hover over the **own** unit `other` (the
/// unit under the cursor) — the shared body of [`air_move_over_own_unit`] and
/// the air arm of [`crate::cursor::window_cursor`].
///
/// Manual (the Interplay oracle): "Once aircrafts are created in an Air Unit
/// Plant, they can fly to any square within their range, whether over land or
/// sea. They can also "park" in any square"
/// (`game-assets/text/manual.txt:3365-3367`). The simulation already allows
/// the stack: `Access_IsAccessible` (`access.cpp:107-137`) blocks an aircraft's
/// destination only with another **air** unit (`AccessModifier_SameClassBlocks`
/// compares air with air); a ground/sea unit or a `STATIONARY` building leaves
/// `result = 4`, so `ORDER_MOVE`/`ORDER_STATE_INIT` (`game_manager.cpp:6892-6898`)
/// makes the aircraft hover above it.
///
/// `Access_GetTeamUnit` (`access.cpp:1804-1839`) finds an own unit only with
/// `SELECTABLE` (`0x400000`) and `GetOrder() != ORDER_IDLE`. A building carries
/// both `SELECTABLE` and `STATIONARY` (`0x200`; e.g. `MININGST` `0x01604210`),
/// so it is a hover target as well.
///
/// What stays a **selection** (`CURSOR_FRIEND`, `game_manager.cpp:4456-4457`):
/// * another own **aircraft** in the cell — air over air is blocked by
///   `SameClassBlocks`, so the click picks that aircraft;
/// * the aircraft itself or its own cell — it is already there, so the click is
///   the unit menu/stack walk (`GameManager_ClickUnit`, `:6265-6290`);
/// * `GROUND_COVER` (`ROAD`/`BRIDGE`/`WTRPLTFM`) and a `LANDPAD` — their move
///   path is `clicks_through_unit_to_move`, which runs before this predicate.
pub(crate) fn air_hovers_over_own(aircraft: &UnitInfo, other: &UnitInfo) -> bool {
    // C++ branch "the unit is not ready for orders" (`game_manager.cpp:4305-4338`)
    // runs before the class branch: a mid-move/firing/disabled/loading aircraft
    // gets `CURSOR_FRIEND`/`CURSOR_UNIT_NO_GO`, so the click must not give a new
    // order (the cursor already follows that branch).
    if !air_ready_for_orders(aircraft)
        || !aircraft.is_air()
        || aircraft.hits == 0
        || aircraft.team != other.team
        || aircraft.orders == UnitOrder::Idle
        || other.hits == 0
        || other.orders == UnitOrder::Idle
        || other.flags & unit_flags::SELECTABLE == 0
        || aircraft.id == other.id
        || aircraft.grid == other.grid
        || other.is_air()
        || other.unit_type == UnitType::LandingPad
        || other.flags & unit_flags::GROUND_COVER != 0
    {
        return false;
    }

    // A mobile ground/sea/amphibious unit or any other `STATIONARY` own unit —
    // a building, a turret, a mine: the aircraft hovers above it.
    other.is_ground() || other.is_sea() || other.is_amphibious() || !other.is_mobile()
}

/// Whether an LMB on the **own** unit `clicked` moves the aircraft `selected`
/// onto that unit's cell — the aircraft hovers above its own ground/water unit
/// or its own building (the owner-confirmed behavior).
///
/// This is the own-unit counterpart of [`air_move_over_foreign_unit`]: C++
/// `GameManager_GetWindowCursor` ends such a click on `CURSOR_FRIEND`
/// (`game_manager.cpp:4456-4457`) and `CURSOR_FRIEND` →
/// `GameManager_ClickUnit` selects the own unit (`:6844-6852`, `:6265-6268`).
/// The manual and `Access_IsAccessible` (see [`air_hovers_over_own`]) do not
/// make an exception for own units, and the simulation already accepts the move,
/// so the click must give `ORDER_MOVE`/`ORDER_STATE_INIT` (`:6892-6898`) and
/// keep the focus on the aircraft. Only the input routing changes — the
/// simulation, the snapshot and the CRC are untouched.
///
/// `cursor_mode`/`targeting_mode`/`enter_mode` still take priority in the
/// caller: C++ checks them before the class branch (`:4384`/`:4416`), and the
/// load arm of the air branch (`:4442-4454`) before the friend check.
pub fn air_move_over_own_unit(state: StateRef<'_>, selected: UnitId, clicked: UnitId) -> bool {
    let (Some(aircraft), Some(other)) = (state.unit(selected), state.unit(clicked)) else {
        return false;
    };

    air_hovers_over_own(aircraft, other)
}
