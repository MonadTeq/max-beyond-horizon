//! Scouting helpers of the training tree: the unsurveyed deposit edge, the
//! unscouted frontier search and the reconnaissance scan-upgrade demand.
//! Split from `economy` under HR-2.2; behaviour-neutral.

use super::*;

use crate::bt::profile::UpgradeOrder;

/// The scan upgrade demand of `CheckReconnaissanceNeeds`
/// (`aiplayer.cpp:1656-1684`).
///
/// Every spotted armed enemy type the recon type can attack sets the needed
/// scan to the enemy's range + 1. Enemies whose base range is already beyond
/// the recon type's base scan are "in another league" and do not compete. A
/// scan order is added only when the needed scan exceeds the team's current
/// scan of the recon type.
pub(super) fn recon_needs_scan(
    view: &max_core::observer::PlayerView,
    recon_type: UnitType,
) -> bool {
    let own_base_scan = base_attribute(view, recon_type, max_core::ATTRIB_SCAN);
    let own_current_scan = current_attribute(view, recon_type, max_core::ATTRIB_SCAN);
    let mut unit_range_max = 0;

    for enemy in &view.visible_units {
        if !enemy.spotted {
            continue;
        }

        let attack =
            max_core::base_unit_values(enemy.unit_type).get_attribute(max_core::ATTRIB_ATTACK);

        if attack <= 0
            || !max_core::access::is_valid_attack_target_type(enemy.unit_type, recon_type)
        {
            continue;
        }

        let enemy_range =
            max_core::base_unit_values(enemy.unit_type).get_attribute(max_core::ATTRIB_RANGE);

        if enemy_range > own_base_scan {
            continue;
        }

        unit_range_max = unit_range_max.max(enemy_range + 1);
    }

    unit_range_max > own_current_scan
}

/// The highest base scan of a spotted enemy of `unit_type`
/// (`GetMaxSpottedScan`, `aiplayer.cpp:1686`).
pub(super) fn max_spotted_scan(view: &max_core::observer::PlayerView, unit_type: UnitType) -> i32 {
    view.visible_units
        .iter()
        .filter(|enemy| enemy.spotted && enemy.unit_type == unit_type)
        .map(|enemy| {
            max_core::base_unit_values(enemy.unit_type).get_attribute(max_core::ATTRIB_SCAN)
        })
        .max()
        .unwrap_or(0)
}

/// One attribute of a type's base values from the observation, with the static
/// table as the fallback.
pub(super) fn base_attribute(
    view: &max_core::observer::PlayerView,
    unit_type: UnitType,
    attribute: u8,
) -> i32 {
    view.economy
        .base_values
        .get(unit_type as usize)
        .map_or_else(
            || max_core::base_unit_values(unit_type).get_attribute(attribute),
            |values| values.get_attribute(attribute),
        )
}

/// One attribute of a type's current values from the observation, with the
/// static table as the fallback.
pub(super) fn current_attribute(
    view: &max_core::observer::PlayerView,
    unit_type: UnitType,
    attribute: u8,
) -> i32 {
    view.economy
        .current_values
        .get(unit_type as usize)
        .map_or_else(
            || max_core::base_unit_values(unit_type).get_attribute(attribute),
            |values| values.get_attribute(attribute),
        )
}

/// The recon scan orders of `ChooseStrategicBuildOrders(false)`
/// (`aiplayer.cpp:1700-1738`): `SCANNER`, `AWAC`, `FASTBOAT`, `SCOUT` and the
/// `COMMANDO`/`SUBMARNE` scan counter when a spotted `INFANTRY`/`CORVETTE`
/// out-scans them.
pub(super) fn reconnaissance_scan_orders(blackboard: &AiBlackboard) -> Vec<UpgradeOrder> {
    let Some(view) = blackboard.view() else {
        return Vec::new();
    };

    let mut orders = Vec::new();

    for recon_type in [
        UnitType::Scanner,
        UnitType::Awac,
        UnitType::Escort,
        UnitType::Scout,
    ] {
        if recon_needs_scan(view, recon_type) {
            orders.push(UpgradeOrder {
                unit_type: recon_type,
                attribute: max_core::ATTRIB_SCAN,
            });
        }
    }

    if max_spotted_scan(view, UnitType::Infantry)
        >= current_attribute(view, UnitType::Infiltrator, max_core::ATTRIB_SCAN)
    {
        orders.push(UpgradeOrder {
            unit_type: UnitType::Infiltrator,
            attribute: max_core::ATTRIB_SCAN,
        });
    }

    if max_spotted_scan(view, UnitType::Corvette)
        >= current_attribute(view, UnitType::Submarine, max_core::ATTRIB_SCAN)
    {
        orders.push(UpgradeOrder {
            unit_type: UnitType::Submarine,
            attribute: max_core::ATTRIB_SCAN,
        });
    }

    orders
}

/// Whether the 3×3 window of a known deposit has a cell the team has not
/// surveyed yet (`TaskSurvey::Execute`, `tasksurvey.cpp:86-99`).
pub(super) fn deposit_has_unsurveyed_edge(
    blackboard: &AiBlackboard,
    view: &max_core::observer::PlayerView,
    deposit: Point,
) -> bool {
    for dy in -1..=1 {
        for dx in -1..=1 {
            let cell = Point::new(deposit.x + dx, deposit.y + dy);

            if !heuristics::in_bounds(cell) || blackboard.is_surveyed(cell) {
                continue;
            }

            let Some(index) = heuristics::map_index(view, cell) else {
                continue;
            };

            // `Access_GetSurfaceType(index_x, index_y) != SURFACE_TYPE_AIR`
            // with the raw `SURFACE_TYPE_AIR` bit of the map byte.
            if view.map.surface.get(index).copied().unwrap_or(0) != 0x08 {
                return true;
            }
        }
    }

    false
}

/// The nearest unscouted cell on the first unscouted ring around the team hub
/// (`TaskExplore` → `TaskSearchDestination`, `taskexplore.cpp:85-122`).
///
/// The cells come only from the slot's observation and its own scan memory:
/// the target is on the surface the unit travels (`IsVisited`), and the ring
/// is measured from `hub` (the `GetTeamClusterCoordinates` task point). Ties
/// keep the cell nearest to the unit, then the canonical row-major order.
pub(super) fn explore_destination(blackboard: &AiBlackboard, unit: &ViewUnit) -> Option<Point> {
    let view = blackboard.view()?;
    let hub = heuristics::hub(view);
    let surface = heuristics::surface_of(unit.unit_type);
    let mut best: Option<(i16, i16, i16, i16, Point)> = None;

    for y in 0..max_core::MAP_HEIGHT {
        for x in 0..max_core::MAP_WIDTH {
            let cell = Point::new(x, y);

            if blackboard.is_scouted(cell) {
                continue;
            }

            let eligible = match surface {
                1 => heuristics::is_water(view, cell),
                2 => true,
                _ => heuristics::is_land(view, cell),
            };

            if !eligible {
                continue;
            }

            let ring = blackboard::chebyshev(hub, cell);
            let distance = blackboard::chebyshev(unit.grid, cell);

            if best
                .as_ref()
                .is_none_or(|(best_ring, best_distance, best_x, best_y, _)| {
                    (ring, distance, x, y) < (*best_ring, *best_distance, *best_x, *best_y)
                })
            {
                best = Some((ring, distance, x, y, cell));
            }
        }
    }

    best.map(|(_, _, _, _, cell)| cell)
}

/// Sends one unit toward an exploration cell (the `TaskMove` of `TaskExplore`).
pub(super) fn issue_explore_move(
    blackboard: &mut AiBlackboard,
    outbox: &mut Outbox,
    unit: &ViewUnit,
    destination: Point,
) -> Status {
    if destination == unit.grid {
        return Status::Failure;
    }

    if already_issued(blackboard, unit, UnitOrder::Move, destination)
        || move_issued_this_turn(blackboard, unit)
    {
        return Status::Failure;
    }

    let source = OrderSource::from_view(unit);

    match move_order_from_source(&source, UnitId(unit.id), destination) {
        Some(command) => {
            outbox.push(command);
            blackboard.mark_issued(UnitId(unit.id), UnitOrder::Move, destination);

            Status::Success
        }
        None => Status::Failure,
    }
}
