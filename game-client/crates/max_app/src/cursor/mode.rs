//! Cursor modes: unit actions, transfers, builder and air cursors.
//!
//! Split from `cursor` under HR-2.2; behaviour-neutral.

use super::*;

/// `GameManager_IsUnitNextToPosition` (`game_manager.cpp:3208`): a cell in
/// the neighborhood of a unit (for a 2×2 building — expanded by 1 in all directions).
pub fn is_unit_next_to_position(unit: &UnitInfo, grid: Point) -> bool {
    let size = if unit.is_quad() { 2 } else { 1 };

    i32::from(unit.grid.x) - 1 <= i32::from(grid.x)
        && i32::from(unit.grid.x) + size >= i32::from(grid.x)
        && i32::from(unit.grid.y) - 1 <= i32::from(grid.y)
        && i32::from(unit.grid.y) + size >= i32::from(grid.y)
}

/// `Task_IsReadyToTakeOrders` (`task.cpp:105`).
///
/// `Access_GetActiveLoader(unit) == nullptr` is modeled in the port by
/// [`max_core::access::is_engaged`] (a unit that is being loaded/led does not accept
/// orders).
pub fn ready_to_take_orders(state: StateRef<'_>, unit: &UnitInfo) -> bool {
    if unit.hits == 0 {
        return false;
    }

    let order_ok = matches!(unit.orders, UnitOrder::Await | UnitOrder::Sentry)
        || (matches!(unit.orders, UnitOrder::Move | UnitOrder::MoveToUnit)
            && unit.state == UnitOrderState::ExecutingOrder);

    order_ok && !state.is_engaged(unit)
}

/// `Access_GetEnemyUnit(team, x, y, flags)` (`access.cpp:1731`): a visible enemy in
/// the cell (first regular units, then ground cover/mines).
pub fn get_enemy_unit(
    state: StateRef<'_>,
    team: TeamId,
    grid: Point,
    flags: u32,
) -> Option<UnitId> {
    let mut fallback = None;

    for id in state.units_at(grid).iter().copied() {
        let Some(other) = state.unit(id) else {
            continue;
        };

        if other.team == team
            || !other.is_visible_to_team(team)
            || other.orders == UnitOrder::Idle
            || other.flags & flags == 0
            || other.orders == UnitOrder::Explode
            || other.state == UnitOrderState::Destroy
        {
            continue;
        }

        let ground_cover = other.flags & unit_flags::GROUND_COVER != 0;

        if !ground_cover || matches!(other.unit_type, UnitType::LandMine | UnitType::SeaMine) {
            return resolve_tape_parent(state, id);
        }

        if fallback.is_none() {
            fallback = Some(id);
        }
    }

    fallback.and_then(|id| resolve_tape_parent(state, id))
}

/// The tail of `Access_GetTeamUnit`/`Access_GetEnemyUnit`: the tape belongs to
/// the builder (`unit = unit->GetParent()`).
pub(crate) fn resolve_tape_parent(state: StateRef<'_>, id: UnitId) -> Option<UnitId> {
    let unit = state.unit(id)?;

    if matches!(unit.unit_type, UnitType::LargeTape | UnitType::SmallTape) {
        unit.parent_unit
    } else {
        Some(id)
    }
}

/// `GameManager_IsValidTransferTarget` (`game_manager.cpp:6084`).
///
/// C++ compares `Complex*` pointers; the port's [`max_core::team::ComplexId`] is
/// unique only within a team, so the team of the complex member is compared too —
/// otherwise an enemy complex with the same numeric id would accept a transfer.
pub fn is_valid_transfer_target(state: StateRef<'_>, unit1: &UnitInfo, unit2: &UnitInfo) -> bool {
    if unit1.id == unit2.id {
        return false;
    }

    if let Some(complex) = unit2.complex {
        for id in state.unit_list(UnitListKind::Stationary) {
            let Some(other) = state.unit(*id) else {
                continue;
            };

            if other.complex == Some(complex)
                && other.team == unit2.team
                && is_unit_next_to_position(other, unit1.grid)
            {
                return true;
            }
        }

        false
    } else {
        is_unit_next_to_position(unit2, unit1.grid)
    }
}

/// `GameManager_IsGroupOrderInterrupted` (`access.cpp:2390`): the group has
/// a unit that is still moving.
pub fn is_group_order_interrupted(state: StateRef<'_>, unit: &UnitInfo) -> bool {
    let Some(members) = state.group_members_of(unit.id) else {
        return false;
    };

    members.iter().any(|id| {
        state.unit(*id).is_some_and(|other| {
            matches!(other.orders, UnitOrder::Move | UnitOrder::MoveToAttack)
                && matches!(
                    other.state,
                    UnitOrderState::InProgress
                        | UnitOrderState::InTransition
                        | UnitOrderState::NewOrder
                )
        })
    })
}

/// `GameManager_GetBuilderUnitCursor` (`game_manager.cpp:5829`).
///
/// The site selection branch (`SELECT_SITE`) comes here only from
/// `GameManager_GetWindowCursor`; in the port the site ghost lives in
/// [`crate::buildsite`] and is checked before this function is called
/// ([`session_cursor`]).
pub fn builder_unit_cursor(
    state: StateRef<'_>,
    player_team: TeamId,
    unit1: &UnitInfo,
    grid: Point,
    team_unit: Option<&UnitInfo>,
) -> CursorId {
    if unit1.state == UnitOrderState::UnitReady {
        let next_to_parent = unit1
            .parent_unit
            .and_then(|id| state.unit(id))
            .is_some_and(|parent| is_unit_next_to_position(parent, grid));

        if next_to_parent
            && state.is_accessible(
                unit1.unit_type,
                player_team,
                grid,
                access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
            ) > 0
        {
            CursorId::UnitGo
        } else if team_unit.is_some() {
            CursorId::Friend
        } else {
            CursorId::UnitNoGo
        }
    } else if team_unit.is_some() {
        CursorId::Friend
    } else {
        CursorId::UnitNoGo
    }
}

/// `GameManager_GetAirUnitCursor` (`game_manager.cpp:5937`): the order
/// `ORDER_IDLE` of the unit (tape/inside a building) — `CURSOR_ACTIVATE`.
pub fn air_unit_cursor(
    state: StateRef<'_>,
    player_team: TeamId,
    unit1: &UnitInfo,
    grid: Point,
    team_unit: Option<&UnitInfo>,
) -> CursorId {
    let parent = unit1.parent_unit.and_then(|id| state.unit(id));

    if let Some(parent) = parent {
        if is_unit_next_to_position(parent, grid)
            && state.is_accessible(
                unit1.unit_type,
                player_team,
                grid,
                access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
            ) > 0
        {
            let inside = unit1.is_air()
                && i32::from(parent.grid.x) <= i32::from(grid.x)
                && i32::from(parent.grid.x) + 1 >= i32::from(grid.x)
                && i32::from(parent.grid.y) <= i32::from(grid.y)
                && i32::from(parent.grid.y) + 1 >= i32::from(grid.y);

            return if inside {
                CursorId::Friend
            } else {
                CursorId::Activate
            };
        }
    }

    if team_unit.is_some() {
        CursorId::Friend
    } else {
        CursorId::UnitNoGo
    }
}

/// `GameManager_GetUnitActionCursor` (`game_manager.cpp:5976`): the cursor for
/// a ground/sea unit — movement, X-FER (`CURSOR_TRANSFER`),
/// `repair` (`CURSOR_REPAIR`), `reload` (`CURSOR_RELOAD`), `load` (`CURSOR_LOAD`).
///
/// `cursor` — the C++ `unit->cursor` mode; in the port it lives in
/// [`crate::hud::HudState::cursor_mode`] and is passed here explicitly.
pub fn unit_action_cursor(
    state: StateRef<'_>,
    player_team: TeamId,
    unit1: &UnitInfo,
    grid: Point,
    team_unit: Option<&UnitInfo>,
    shift_pressed: bool,
    cursor: u8,
) -> CursorId {
    let accessible = state.is_accessible(
        unit1.unit_type,
        player_team,
        grid,
        access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
    ) > 0;

    if accessible {
        if team_unit.is_some_and(|team| team.is_air()) {
            CursorId::Friend
        } else if unit1.orders == UnitOrder::Clear {
            CursorId::UnitNoGo
        } else if shift_pressed {
            CursorId::Way
        } else {
            CursorId::UnitGo
        }
    } else if let Some(team_unit) = team_unit {
        let capacity = unit1
            .base_values
            .get_attribute(max_core::unit_values::ATTRIB_STORAGE);

        if cursor == crate::unitmenu::CURSOR_TRANSFER
            || cursor == crate::unitmenu::CURSOR_LOAD
            || cursor == crate::unitmenu::CURSOR_REPAIR
            || cursor == crate::unitmenu::CURSOR_RELOAD
        {
            // C++: `unit1->cursor == CURSOR_ARROW_SW` — 7, i.e. the `load` mode
            // (and `repair`/`reload`/`x-fer` fall into `else` below).
            if cursor == crate::unitmenu::CURSOR_LOAD && i32::from(unit1.storage) < capacity {
                let land = state
                    .get_team_unit_by_environments(
                        grid,
                        player_team,
                        &[Environment::Ground, Environment::Amphibious],
                    )
                    .and_then(|id| state.unit(id));

                if let Some(land) = land {
                    if ready_to_take_orders(state, land) {
                        if unit1.unit_type == UnitType::ArmouredPersonnelCarrier
                            && matches!(land.unit_type, UnitType::Infiltrator | UnitType::Infantry)
                        {
                            return CursorId::Load;
                        }

                        if unit1.unit_type == UnitType::SeaTransport {
                            return CursorId::Load;
                        }
                    }
                }

                return CursorId::Friend;
            }

            if cursor != crate::unitmenu::CURSOR_LOAD {
                // The common C++ branch: `CURSOR_ARROW_NE` — X-FER, `E` — repair,
                // `S` — reload; checked only for an adjacent target.
                if is_unit_next_to_position(unit1, grid)
                    && unit1.id != team_unit.id
                    && team_unit.hits > 0
                {
                    return match cursor {
                        crate::unitmenu::CURSOR_TRANSFER => {
                            if transfer_target_accepts(state, unit1, team_unit) {
                                CursorId::Transfer
                            } else {
                                CursorId::Friend
                            }
                        }
                        crate::unitmenu::CURSOR_REPAIR => {
                            if i32::from(team_unit.hits)
                                < team_unit
                                    .base_values
                                    .get_attribute(max_core::unit_values::ATTRIB_HITS)
                            {
                                CursorId::Repair
                            } else {
                                CursorId::Friend
                            }
                        }
                        crate::unitmenu::CURSOR_RELOAD => {
                            if i32::from(team_unit.ammo)
                                < team_unit
                                    .base_values
                                    .get_attribute(max_core::unit_values::ATTRIB_AMMO)
                            {
                                CursorId::Reload
                            } else {
                                CursorId::Friend
                            }
                        }
                        _ => CursorId::Friend,
                    };
                }
            }
        }

        CursorId::Friend
    } else {
        CursorId::UnitNoGo
    }
}

/// `CURSOR_ARROW_NE` (`x-fer`) check from `GameManager_GetUnitActionCursor`:
/// the same cargo category, the target is not in `CLEAR`/`BUILD`, or the target building
/// has a receiver of the needed cargo in the complex.
pub(crate) fn transfer_target_accepts(
    state: StateRef<'_>,
    unit1: &UnitInfo,
    target: &UnitInfo,
) -> bool {
    let cargo = max_core::victory::cargo_type_of(unit1.unit_type);

    if max_core::victory::cargo_type_of(target.unit_type) == cargo
        && target.orders != UnitOrder::Clear
        && target.orders != UnitOrder::Build
    {
        return true;
    }

    if unit1.is_mobile() && !target.is_mobile() {
        if let Some(complex) = target.complex {
            return state
                .find_unit_with_cargo_type(target.team, complex, cargo)
                .is_some();
        }
    }

    false
}

/// `GameManager_GetMilitaryCursor` (`game_manager.cpp:6150`): the cursor on
/// a valid target — `CURSOR_ENEMY`, `CURSOR_FAR_TARGET`, `CURSOR_DISABLE`,
/// `CURSOR_STEAL`, otherwise `CURSOR_UNIT_NO_GO`.
///
/// `targeting_mode` is the live `GameManager_SelectedUnit->targeting_mode`
/// (`:6171`): the port keeps that UI field in [`crate::hud::HudState`], not in
/// `UnitInfo` (the field there is the save's stale copy).
pub fn military_cursor(
    state: StateRef<'_>,
    selected: &UnitInfo,
    grid: Point,
    cursor: u8,
    targeting_mode: bool,
) -> CursorId {
    if selected.delayed_reaction != 0 {
        return CursorId::UnitNoGo;
    }

    if selected.unit_type != UnitType::Infiltrator {
        if selected.weapon != 2 {
            return CursorId::UnitNoGo;
        }

        if selected.ammo == 0 && state.group_members_of(selected.id).is_none() {
            return CursorId::UnitNoGo;
        }
    }

    let Some(target_id) = state.get_attack_target(selected, grid, false) else {
        return CursorId::UnitNoGo;
    };
    let Some(target) = state.unit(target_id) else {
        return CursorId::UnitNoGo;
    };

    // A commando outside targeting mode: nearby — steal/disable by direction.
    if selected.unit_type == UnitType::Infiltrator
        && !targeting_mode
        && is_unit_next_to_position(selected, grid)
    {
        let disable = cursor == crate::unitmenu::CURSOR_DISABLE || cursor == 0;
        let steal = cursor == crate::unitmenu::CURSOR_STEAL || cursor == 0;

        if disable
            && crate::unitmenu::is_valid_stealth_target(
                state,
                selected,
                target,
                UnitOrder::AwaitDisableUnit,
            )
        {
            return CursorId::Disable;
        }

        if steal
            && crate::unitmenu::is_valid_stealth_target(
                state,
                selected,
                target,
                UnitOrder::AwaitStealUnit,
            )
        {
            return CursorId::Steal;
        }
    }

    if selected.weapon != 2 {
        return CursorId::UnitNoGo;
    }

    if selected.ammo == 0 && state.group_members_of(selected.id).is_none() {
        return CursorId::UnitNoGo;
    }

    let range = selected
        .base_values
        .get_attribute(max_core::unit_values::ATTRIB_RANGE);

    if state.is_within_attack_range(selected, grid, range) {
        if selected.ammo > 0 {
            CursorId::Enemy
        } else {
            CursorId::UnitNoGo
        }
    } else if !selected.is_mobile() {
        CursorId::UnitNoGo
    } else {
        CursorId::FarTarget
    }
}
