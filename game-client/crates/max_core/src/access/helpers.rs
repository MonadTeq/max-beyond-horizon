//! C++ helper values of `Access_*`: site geometry, casualties and turning.
//! Split from `access` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// C++ helper values (`Access_*`)
// ---------------------------------------------------------------------------

/// `Access_IsTeamInUnitLists` (`access.cpp`) — whether the team has a unit in the lists.
#[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
pub(crate) fn is_team_in_unit_lists(state: &GameState, team: TeamId) -> bool {
    for kind in crate::unit::UnitListKind::ALL {
        for id in state.unit_list(kind) {
            if let Some(unit) = state.unit(*id) {
                if unit.team == team {
                    return true;
                }
            }
        }
    }
    false
}

/// An `Access_GetUnit2`-like search: the first live unit on the cell.
#[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
#[inline]
pub(crate) fn first_unit_at(state: &GameState, grid: Point) -> Option<UnitId> {
    state.units_at(grid).first().copied()
}

/// `Access_IsAnyLandPresent` (`access.cpp:1030`) — whether there is land in the 2×2 area.
#[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
pub(crate) fn is_any_land_present(state: &GameState, grid: Point, flags: u32) -> bool {
    let is_land = |x: i16, y: i16| surface_type(state, Point::new(x, y)) == SURFACE_TYPE_LAND;

    if Footprint::from_flags(flags).is_quad() {
        is_land(grid.x + 1, grid.y)
            || is_land(grid.x, grid.y + 1)
            || is_land(grid.x + 1, grid.y + 1)
            || is_land(grid.x, grid.y)
    } else {
        is_land(grid.x, grid.y)
    }
}

/// `Access_IsFullyLandCovered` (`access.cpp:1050`).
pub(crate) fn is_fully_land_covered(state: &GameState, grid: Point, flags: u32) -> bool {
    let is_land = |x: i16, y: i16| surface_type(state, Point::new(x, y)) == SURFACE_TYPE_LAND;

    if Footprint::from_flags(flags).is_single()
        || (is_land(grid.x + 1, grid.y)
            && is_land(grid.x, grid.y + 1)
            && is_land(grid.x + 1, grid.y + 1))
    {
        is_land(grid.x, grid.y)
    } else {
        false
    }
}

/// `UnitInfo::GetAttackRange` (`unitinfo.cpp:3888`) — the maximum attack
/// distance given the remaining movement.
pub fn get_attack_range(unit: &UnitInfo) -> i32 {
    let rounds = unit
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_ROUNDS);
    if rounds > 0 {
        if unit
            .base_values
            .get_attribute(crate::unit_values::ATTRIB_MOVE_AND_FIRE)
            != 0
        {
            unit.base_values.get_attribute(ATTRIB_RANGE)
                + unit.base_values.get_attribute(ATTRIB_SPEED) / 2
        } else {
            ((rounds - 1) * unit.base_values.get_attribute(ATTRIB_SPEED)) / rounds
                + unit.base_values.get_attribute(ATTRIB_RANGE)
        }
    } else {
        0
    }
}

/// `UnitsManager_IsAccessible` (`units_manager.cpp:4987`): the 2×2 site for
/// a building (all four cells are passable for its type).
#[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
pub(crate) fn is_accessible_for_building(
    state: &GameState,
    unit_type: UnitType,
    team: TeamId,
    grid: Point,
) -> bool {
    if grid.x < 0
        || grid.y < 0
        || grid.x > crate::geo::MAP_WIDTH - 2
        || grid.y > crate::geo::MAP_HEIGHT - 2
    {
        return false;
    }

    is_accessible(
        state,
        unit_type,
        team,
        grid,
        ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
    ) != 0
        && is_accessible(
            state,
            unit_type,
            team,
            Point::new(grid.x + 1, grid.y),
            ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
        ) != 0
        && is_accessible(
            state,
            unit_type,
            team,
            Point::new(grid.x, grid.y + 1),
            ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
        ) != 0
        && is_accessible(
            state,
            unit_type,
            team,
            Point::new(grid.x + 1, grid.y + 1),
            ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
        ) != 0
}

/// `Access_IsWithinMovementRange` (`access.cpp`): whether the remaining speed is enough
/// for the current path.
#[allow(dead_code)] // Oracle trace: C++ parity, no gameplay caller yet.
pub(crate) fn is_within_movement_range(state: &GameState, unit: &UnitInfo) -> bool {
    if unit.speed == 0 {
        return false;
    }
    match unit.path.as_ref() {
        None => true,
        Some(crate::unit::UnitPath::Ground(path)) => {
            let mut x = unit.grid.x;
            let mut y = unit.grid.y;
            let mut cost = 0i32;
            for step in path.steps.iter().skip(path.step_index as usize) {
                if step.x != 0 || step.y != 0 {
                    x += i16::from(step.x);
                    y += i16::from(step.y);
                    let mut step_cost =
                        is_accessible_unit(state, unit, Point::new(x, y), ACCESS_MODIFIER_NONE)
                            as i32;
                    if step.x != 0 && step.y != 0 {
                        step_cost = (step_cost * 3) / 2;
                    }
                    cost += step_cost;
                }
            }
            cost < i32::from(unit.speed) * 4 + i32::from(unit.move_fraction)
        }
        Some(_) => true,
    }
}

/// `Access_GetRepairShopClientCount` (`access.cpp:1300`) — for P3 repair.
pub(crate) fn get_repair_shop_client_count(
    state: &GameState,
    team: TeamId,
    unit_type: UnitType,
) -> i32 {
    use crate::enums::unit_flags::ELECTRONIC_UNIT;
    let (list, flags) = match unit_type {
        UnitType::Depot => (
            crate::unit::UnitListKind::MobileLandSea,
            MOBILE_LAND_UNIT | ELECTRONIC_UNIT,
        ),
        UnitType::Hangar => (
            crate::unit::UnitListKind::MobileAir,
            MOBILE_AIR_UNIT | ELECTRONIC_UNIT,
        ),
        UnitType::Dock => (
            crate::unit::UnitListKind::MobileLandSea,
            MOBILE_SEA_UNIT | ELECTRONIC_UNIT,
        ),
        UnitType::Barracks => (crate::unit::UnitListKind::MobileLandSea, MOBILE_LAND_UNIT),
        _ => return 0,
    };

    let mut result = 0;
    for id in state.unit_list(list) {
        let Some(unit) = state.unit(*id) else {
            continue;
        };
        let unit_flags =
            unit.flags & (MOBILE_AIR_UNIT | MOBILE_LAND_UNIT | MOBILE_SEA_UNIT | ELECTRONIC_UNIT);
        if unit.team == team && unit_flags == flags && unit.hits > 0 {
            result += 1;
        }
    }
    result
}

/// A `Task_IsAdjacent`-like check for stealth actions: the target is on a cell
/// next to the unit (diagonals included).
pub fn is_adjacent_to_grid(unit: &UnitInfo, grid: Point) -> bool {
    let dx = (i32::from(unit.grid.x) - i32::from(grid.x)).abs();
    let dy = (i32::from(unit.grid.y) - i32::from(grid.y)).abs();
    dx <= 1 && dy <= 1 && (dx != 0 || dy != 0)
}

/// The target's `storage` attribute value (`ComputeUnitStorage`): used by
/// `AttemptStealthAction` to check whether the transport is full.
pub fn is_transporter_full(unit: &UnitInfo) -> bool {
    i32::from(unit.storage) >= unit.base_values.get_attribute(ATTRIB_STORAGE)
}

/// `Access_DestroyUtilities` (`access.cpp`): removes utilities from a cell —
/// tapes/cones always, road/slabs/rubble/connectors — by flags.
pub(crate) fn destroy_utilities(
    state: &mut GameState,
    grid: Point,
    remove_slabs: bool,
    remove_rubble: bool,
    remove_connectors: bool,
    remove_road: bool,
) {
    let ids = state.units_at(grid).to_vec();

    for id in ids {
        let Some(unit) = state.unit(id) else { continue };
        let destroy = match unit.unit_type {
            UnitType::SmallTape
            | UnitType::LargeTape
            | UnitType::SmallCones
            | UnitType::LargeCones => true,
            UnitType::Road => remove_road,
            UnitType::SmallSlab | UnitType::LargeSlab => remove_slabs,
            // `UnitsManager_RemoveConnections` — P3 complex logic.
            UnitType::Connector => remove_connectors,
            UnitType::SmallRubble | UnitType::LargeRubble => remove_rubble,
            _ => false,
        };

        if destroy {
            state.destroy_unit(id);
        }
    }
}

/// `UnitsManager_DestroyUnit` casualty counting (`units_manager.cpp:2233-2272`):
/// the destroyed unit **and the units it holds** are added to their team's
/// `casualties[unit_type]` table — the numbers of the Reports `Casualties` tab
/// (`ReportMenu::DrawCasualties`, `reportmenu.cpp:732-785`).
///
/// The oracle counts only when the caller passes `count_casualty = true`
/// (`UnitsManager_DestroyUnit(unit, true)`); `UnitsManager_BuildClearing` forwards
/// its own `mode`, so a unit removed with the quick-build menu / the site tape is
/// not a casualty. The filter repeats the C++ one: an id, no `EXPLODING`/`MISSILE_UNIT`
/// flag and a `SELECTABLE` type.
///
/// Held units — a transport/hangar with `ORDER_IDLE` children — are counted first,
/// with one extra level for a transport carried by a transport
/// (`units_manager.cpp:2239-2267`).
pub(crate) fn count_destroyed_casualties(state: &mut GameState, unit_id: UnitId) {
    let Some(unit) = state.unit(unit_id).cloned() else {
        return;
    };

    if unit.flags & (crate::enums::unit_flags::EXPLODING | crate::enums::unit_flags::MISSILE_UNIT)
        != 0
        || unit.flags & SELECTABLE == 0
    {
        return;
    }

    // `Access_IsHeldByUnit`: a child with `ORDER_IDLE` and `GetParent() == unit`.
    let held_by = |state: &GameState, parent: UnitId| -> Vec<UnitId> {
        state
            .unit_ids_in_order()
            .into_iter()
            .filter(|other| {
                state.unit(*other).is_some_and(|held| {
                    held.parent_unit == Some(parent) && held.orders == UnitOrder::Idle
                })
            })
            .collect()
    };

    if matches!(
        unit.unit_type,
        UnitType::Hangar
            | UnitType::AirUnitsPlant
            | UnitType::SeaTransport
            | UnitType::AirTransport
            | UnitType::ArmouredPersonnelCarrier
    ) {
        for held_id in held_by(state, unit_id) {
            let Some(held) = state.unit(held_id).cloned() else {
                continue;
            };

            add_casualty(state, held.team, held.unit_type);

            // A transport inside the transport: one nested level, as C++.
            if matches!(
                held.unit_type,
                UnitType::SeaTransport
                    | UnitType::AirTransport
                    | UnitType::ArmouredPersonnelCarrier
            ) {
                for nested_id in held_by(state, held_id) {
                    let Some(nested) = state.unit(nested_id).cloned() else {
                        continue;
                    };

                    add_casualty(state, nested.team, nested.unit_type);
                }
            }
        }
    }

    add_casualty(state, unit.team, unit.unit_type);
}

/// `++UnitsManager_TeamInfo[team].casualties[unit_type]` (`units_manager.cpp:2271`).
pub(crate) fn add_casualty(state: &mut GameState, team: TeamId, unit_type: UnitType) {
    let Some(info) = state.teams.get_mut(team.0 as usize) else {
        return;
    };
    let index = unit_type as usize;

    if let Some(slot) = info.casualties.get_mut(index) {
        *slot = slot.wrapping_add(1);
    }
}

/// `UnitsManager_BuildClearing(unit, mode)` (`units_manager.cpp:3646-3805`) —
/// destroying a unit while leaving rubble.
///
/// C++:
/// 1. `rubble_type = LRGRUBLE` for `BUILDING`, otherwise `SMLRUBLE`, but only if
///    `mode` (the unit was destroyed, not removed), the type is not `COMMANDO`/`INFANTRY`, there are no
///    `CONNECTOR_UNIT`/`HOVERING` flags and the cell is **entirely on land**
///    (`Access_IsFullyLandCovered`, `access.cpp:1049`);
/// 2. `cargo_amount = GetNormalRateBuildCost() / 2` (+ `storage` for raw materials);
/// 3. `Access_DestroyGroundCovers(unit)` — road/site under the rubble;
/// 4. `UnitsManager_DestroyUnit(unit, mode)`;
/// 5. `Access_DestroyUtilities(grid, true, …, false, false)` for a `BUILDING`/
///    `STANDALONE` unit, a **mid-construction** builder (`build_time != 0` and a
///    non-empty queue, in any order the death window leaves behind) and an
///    `ORDER_CLEAR`; a dying `CONSTRCT` moves the cell to the tape anchor and its
///    small rubble becomes `LRGRUBLE` there (`units_manager.cpp:3761-3774`);
/// 6. `UnitsManager_DeployUnit(rubble_type, team, …, Randomizer_Generate(image_count))`
///    and `rubble->storage = cargo_amount` — on the (possibly moved) rubble cell.
///
/// Mines leave no rubble (`rubble_type = INVALID_ID`, `units_manager.cpp:3720`).
///
/// Returns the id of the created rubble (for tests/log).
pub(crate) fn build_clearing(
    state: &mut GameState,
    unit_id: crate::unit::UnitId,
    mode: bool,
) -> Option<crate::unit::UnitId> {
    let unit = state.unit(unit_id)?.clone();
    let team = unit.team;
    let grid = unit.grid;
    let flags = unit.flags;
    let mut rubble_type = None;
    let mut cargo_amount = 0i32;

    let is_mine = matches!(unit.unit_type, UnitType::LandMine | UnitType::SeaMine);

    if mode
        && !is_mine
        && !matches!(unit.unit_type, UnitType::Infiltrator | UnitType::Infantry)
        && flags & (crate::enums::unit_flags::CONNECTOR_UNIT | crate::enums::unit_flags::HOVERING)
            == 0
        && is_fully_land_covered(state, grid, flags)
    {
        rubble_type = Some(if unit.is_quad() {
            UnitType::LargeRubble
        } else {
            UnitType::SmallRubble
        });

        cargo_amount = crate::victory::get_normal_rate_build_cost(&unit) / 2;

        if crate::victory::cargo_type_of(unit.unit_type) == crate::victory::CargoType::Raw {
            cargo_amount += i32::from(unit.storage);
        }
    }

    // `Access_DestroyGroundCovers(unit)` — ground/stationary (not HOVERING).
    if (unit.is_air() || unit.is_ground() || unit.is_amphibious() || !unit.is_mobile())
        && flags & crate::enums::unit_flags::HOVERING == 0
    {
        destroy_ground_covers(state, &unit);
    }

    let remove_rubble = !(unit.unit_type == UnitType::Bulldozer && unit.orders == UnitOrder::Clear);

    // `UnitsManager_DestroyUnit(unit, mode)` — the loss statistics of the Reports
    // `Casualties` tab (`reportmenu.cpp:732-785`).
    if mode {
        count_destroyed_casualties(state, unit_id);
    }

    state.destroy_unit(unit_id);

    // `Access_DestroyUtilities(unit_grid, true, !skip_rubble_removal, false, false)`
    // (`units_manager.cpp:3759-3778`): the slab/tapes are removed under a fixed
    // structure, under an **unfinished** construction (the `is_build_unfinished`
    // captured before `DestroyUnit`, `:3654-3656`) and under a bulldozer's
    // `ORDER_CLEAR`. `STANDALONE` — 1×1 structures with their own site, so the
    // condition does not reduce to the footprint.
    //
    // The order test is deliberately **not** part of this predicate. A `CONSTRCT`
    // spends the tape **enter** animation in `AwaitTapePositioning`/
    // `TapePositioningInit` (`unitinfo.cpp:2784-2785`) with a still non-zero
    // `build_time`, and `RestoreOrders` (`unitinfo.cpp:3783-3794`) returns the dead
    // builder to that order. During the explosion animation the dead builder keeps
    // processing the order (`UnitsManager_ProcessOrder`, `units_manager.cpp:3268`
    // only flags `OrdersPending` for `ORDER_STATE_DESTROY`; `PositionInTape`,
    // `unitinfo.cpp:4414-4441`), so a second `RestoreOrders` resets it to
    // `ORDER_AWAIT` before `UnitsManager_BuildClearing` runs at the explosion
    // midpoint — both in the oracle and in the port. The queue and the non-zero
    // `build_time` are the only invariant that spans every such window: completion
    // (`SpawnNewUnit`) and cancellation (`CancelBuilding`) both zero `build_time`,
    // so the leave window of a finished site stays excluded.
    //
    // The Klei Oracle does not clear the site in the enter window (its condition
    // requires `ORDER_BUILD`); the owner accepted this as a deliberate improvement
    // over the oracle, not a bit-for-bit correction.
    let unfinished = unit.build_time != 0 && !unit.build_list.is_empty();

    let mut rubble_grid = grid;

    if unit.is_quad()
        || flags & crate::enums::unit_flags::STANDALONE != 0
        || unfinished
        || unit.orders == UnitOrder::Clear
    {
        // `units_manager.cpp:3761-3774`: a dying `CONSTRCT` may stand in a corner of
        // its 2×2 site, while the tape (the site anchor) is on another cell of the
        // footprint. The utilities are removed and the rubble is placed at the
        // tape's anchor cell, re-classified from the tape's own surface.
        if unit.unit_type == UnitType::Constructor
            && unfinished
            && rubble_type == Some(UnitType::SmallRubble)
        {
            if let Some(utility) = crate::production::construction_utility_for_builder_clearing(
                state, team, unit_id, grid,
            )
            .and_then(|utility_id| state.unit(utility_id))
            .cloned()
            {
                rubble_grid = utility.grid;
                rubble_type = if is_fully_land_covered(state, rubble_grid, utility.flags) {
                    Some(UnitType::LargeRubble)
                } else {
                    None
                };
            }
        }

        destroy_utilities(state, rubble_grid, true, remove_rubble, false, false);
    }

    let rubble_type = rubble_type?;
    let image_count = crate::frames::frame_info(rubble_type).image_count.max(1);
    let angle = state.rng.generate_i32(i32::from(image_count)) as u8;

    let rubble = state.spawn_unit(rubble_type, team, rubble_grid, 0)?;

    if let Some(rubble_unit) = state.unit_mut(rubble) {
        rubble_unit.angle = angle;
        rubble_unit.image_index = rubble_unit.image_base + i16::from(angle);
        rubble_unit.storage = cargo_amount as i16;
    }

    Some(rubble)
}

/// `Access_DestroyGroundCovers` (`access.cpp`): removes the road/site/
/// platform/bridge under the unit (a building occupies 2×2).
pub(crate) fn destroy_ground_covers(state: &mut GameState, unit: &UnitInfo) {
    let footprint = unit.footprint();
    let positions = if footprint.is_quad() {
        [
            Point::new(unit.grid.x, unit.grid.y),
            Point::new(unit.grid.x + 1, unit.grid.y),
            Point::new(unit.grid.x, unit.grid.y + 1),
            Point::new(unit.grid.x + 1, unit.grid.y + 1),
        ]
    } else {
        [unit.grid; 4]
    };
    let count = if footprint.is_quad() { 4 } else { 1 };

    for position in positions.iter().take(count) {
        for id in state.units_at(*position).to_vec() {
            let Some(other) = state.unit(id) else {
                continue;
            };
            if other.id != unit.id
                && other.state != UnitOrderState::Destroy
                && matches!(
                    other.unit_type,
                    UnitType::Road
                        | UnitType::LandingPad
                        | UnitType::WaterPlatform
                        | UnitType::Bridge
                )
            {
                state.destroy_unit(id);
            }
        }
    }
}

/// `UnitsManager_IsUnloadSiteTaken` (`units_manager.cpp:4074`) — whether the
/// unload site is taken by another air transport.
///
/// Ported fully: a walk over `UnitsManager_MobileAirUnits` in
/// insertion order.
pub(crate) fn is_unload_site_taken(state: &GameState, unit: &UnitInfo) -> bool {
    for id in state.unit_list(crate::unit::UnitListKind::MobileAir) {
        let Some(other) = state.unit(*id) else {
            continue;
        };
        if other.id != unit.id && other.hits > 0 && other.grid == unit.grid {
            let is_suspended = (other.orders == UnitOrder::Disable
                || other.orders == UnitOrder::Explode)
                && other.prior_orders == UnitOrder::Unload
                && other.prior_state == UnitOrderState::UnloadingInProgress;
            if (other.orders == UnitOrder::Unload
                && other.state == UnitOrderState::UnloadingInProgress)
                || is_suspended
            {
                return true;
            }
        }
    }
    false
}

/// Number of turns for which the saboteur disables the target
/// (`UnitsManager_DisableUnit`, `units_manager.cpp:4395`).
pub fn disable_turns(infiltrator: &UnitInfo, target: &UnitInfo) -> i32 {
    let target_speed = target.base_values.get_attribute(ATTRIB_SPEED);
    let target_turns = target.base_values.get_attribute(ATTRIB_TURNS);
    // `unit->GetExperience()` in the oracle — the **derived** rank, not the raw
    // counter (`units_manager.cpp:4395-4413`).
    let experience = infiltrator.rank();
    let mut turns;

    if target_turns == 0 {
        // C++ divides by `ATTRIB_TURNS` (risk 15); 0 is unreachable for game types.
        return 1;
    }

    if target_speed != 0 {
        turns = ((target_speed * (experience + 8)) - (target_turns * i32::from(target.speed)))
            / (target_turns * target_speed);
    } else {
        turns = (experience + 8) / target_turns;
    }

    if turns < 1 {
        turns = 1;
    }

    turns
}
