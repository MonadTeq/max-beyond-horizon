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

/// Chebyshev cells a reconnaissance unit keeps between itself and any visible enemy.
///
/// `Q-AI-07`: the surveyor walked across the map into the enemy base and died. The
/// oracle's `TaskSurvey` tests the AI's damage-potential map before choosing a site
/// (`tasksurvey.cpp:73-83`) and never sends its recon unit into a fight; a recon target
/// near visible enemy assets is not a valid destination for the training tree either.
pub(crate) const RECON_ENEMY_MARGIN: i16 = 4;

/// The cells of `cells` that are safe for reconnaissance: no visible enemy object stands
/// within [`RECON_ENEMY_MARGIN`] and no visible weapon reaches them. The oracle's survey
/// task refuses a site with a positive damage-potential value (`tasksurvey.cpp:83`); the
/// margin additionally covers an enemy base that has not fielded a weapon yet.
pub(super) fn safe_recon_cells(blackboard: &AiBlackboard, cells: Vec<Point>) -> Vec<Point> {
    let threat = blackboard.threat_map();

    cells
        .into_iter()
        .filter(|cell| {
            threat.threat_at(*cell, RECON_ENEMY_MARGIN).is_none() && threat.damage_at(*cell) == 0
        })
        .collect()
}

/// The Chebyshev radius of a survey order around the surveyor.
///
/// `Q-AI-07`: the surveyor crossed the map to the enemy's expansion field and died. The
/// enemy's nearest field is about forty cells away, while the own expansion field of the
/// tournament base stands within ten; twelve cells keeps the surveyor on its own side
/// and still serves the near base. The oracle's `TaskSurvey` is tighter (±5,
/// `tasksurvey.cpp:68-71`) and reaches farther deposits only through `FindDestination`,
/// which the survey branch keeps as its explore fallback.
pub(super) const SURVEY_LOCAL_RADIUS: i16 = 12;

/// [`safe_recon_cells`] restricted to the surveyor's local reach.
pub(super) fn local_recon_cells(
    blackboard: &AiBlackboard,
    cells: Vec<Point>,
    from: Point,
) -> Vec<Point> {
    let local: Vec<Point> = cells
        .into_iter()
        .filter(|cell| blackboard::chebyshev(from, *cell) <= SURVEY_LOCAL_RADIUS)
        .collect();

    safe_recon_cells(blackboard, local)
}

/// The nearest unscouted cell on the first unscouted ring around the team hub
/// (`TaskExplore` → `TaskSearchDestination`, `taskexplore.cpp:85-122`).
///
/// The cells come only from the slot's observation and its own scan memory:
/// the target is on the surface the unit travels (`IsVisited`), and the ring
/// is measured from `hub` (the `GetTeamClusterCoordinates` task point). Ties
/// keep the cell nearest to the unit, then the canonical row-major order.
pub(crate) fn explore_destination(blackboard: &AiBlackboard, unit: &ViewUnit) -> Option<Point> {
    let view = blackboard.view()?;
    let hub = heuristics::hub(view);
    let surface = heuristics::surface_of(unit.unit_type);
    let threat = blackboard.threat_map();
    let mut best: Option<(i16, i16, i16, i16, Point)> = None;

    for y in 0..max_core::MAP_HEIGHT {
        for x in 0..max_core::MAP_WIDTH {
            let cell = Point::new(x, y);

            if blackboard.is_scouted(cell) {
                continue;
            }

            // A recon unit never walks into known enemy fire or right up to a visible
            // enemy: the oracle's search task tests the damage-potential map first.
            if threat.threat_at(cell, RECON_ENEMY_MARGIN).is_some() || threat.damage_at(cell) > 0 {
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
pub(crate) fn issue_explore_move(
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

/// Sends the lowest-id idle surveyor to a deposit edge or the frontier.
pub fn survey_resource_leaf(explore: bool) -> BoxedNode<AiBlackboard> {
    action_leaf("SurveyResource", move |blackboard, outbox| {
        survey_resource(blackboard, outbox, explore)
    })
}

/// The lowest-id idle surveyor finishes the unsurveyed edge of a known deposit, or
/// explores the unscouted frontier.
///
/// The tie among equally near cells is the driver's own die (the reason the seeded
/// generator of the driver exists, §4.6.6) — the same rule the reference demo scout
/// uses.
///
/// `TaskSurvey::Execute` (`tasksurvey.cpp:78-113`) drives the surveyor onto a
/// surveyed deposit cell whose 3×3 window still has an unsurveyed cell; with no
/// such deposit it falls back to `FindDestination`, which explores the nearest
/// unscouted ring around the team hub (`TaskExplore`/`TaskSearchDestination`).
/// The driver keeps the survey edge and scan memories in [`AiBlackboard`]. Under
/// `FogOfWar` a base that has not surveyed yet sees an empty resource list; the
/// frontier walk is the honest replacement for the fixed map-centre march.
pub(super) fn survey_resource(
    blackboard: &mut AiBlackboard,
    outbox: &mut Outbox,
    explore: bool,
) -> Status {
    let unit = blackboard
        .own_surveyors()
        .into_iter()
        .filter(|unit| heuristics::can_be_ordered(unit))
        .min_by_key(|unit| unit.id)
        .cloned();

    let Some(unit) = unit else {
        return Status::Failure;
    };

    // The oracle's survey task skips a site with a positive damage potential
    // (`tasksurvey.cpp:73-83`); the tree also keeps the surveyor on its own side of the
    // map (`Q-AI-07`: it walked across the map to the enemy's deposits and died).
    let known = local_recon_cells(blackboard, unmined_resources(blackboard), unit.grid);

    let edge: Vec<Point> = if let Some(view) = blackboard.view() {
        known
            .iter()
            .copied()
            .filter(|cell| deposit_has_unsurveyed_edge(blackboard, view, *cell))
            .collect()
    } else {
        Vec::new()
    };

    let resources = if !edge.is_empty() {
        edge
    } else if explore {
        // `TaskSurvey::Execute` falls back to `FindDestination(unit, 1)` when no
        // known deposit has an unsurveyed neighbour: the surveyor spirals out
        // (`tasksurvey.cpp:106-113`).
        if let Some(destination) = explore_destination(blackboard, &unit) {
            return issue_explore_move(blackboard, outbox, &unit, destination);
        }

        if known.is_empty() {
            return Status::Failure;
        }

        known
    } else {
        known
    };

    let mut best: Vec<(i16, Point)> = resources
        .iter()
        .map(|cell| (blackboard::chebyshev(unit.grid, *cell), *cell))
        .collect();

    best.sort_by_key(|(distance, cell)| (*distance, cell.x, cell.y));

    let Some(first) = best.first().copied() else {
        return Status::Failure;
    };

    let ring: Vec<Point> = best
        .iter()
        .filter(|(distance, _)| *distance == first.0)
        .map(|(_, cell)| *cell)
        .collect();

    let index = blackboard.rng_mut().choose_index(ring.len()).unwrap_or(0);
    let destination = ring[index];

    if destination == unit.grid {
        return Status::Failure;
    }

    if already_issued(blackboard, &unit, UnitOrder::Move, destination)
        || move_issued_this_turn(blackboard, &unit)
    {
        return Status::Failure;
    }

    let source = OrderSource::from_view(&unit);

    match move_order_from_source(&source, UnitId(unit.id), destination) {
        Some(command) => {
            outbox.push(command);
            blackboard.mark_issued(UnitId(unit.id), UnitOrder::Move, destination);

            Status::Success
        }
        None => Status::Failure,
    }
}

/// Sends every idle scout to the resources no mine covers yet.
pub fn scout_resources_leaf() -> BoxedNode<AiBlackboard> {
    action_leaf("ScoutResources", scout_resources)
}

/// Idle scouts walk to the resources no mine covers yet, or explore the unscouted
/// frontier when the resource list is empty.
///
/// The horde's reconnaissance (`TaskExplore`/`TaskSurvey`, §1.3). Each scout takes the
/// nearest resource cell no mine covers, and the cells are handed out one per scout in
/// Chebyshev order, so a group spreads instead of stacking on one deposit. With no
/// known deposit the scout explores the nearest unscouted ring (`TaskExplore` →
/// `TaskSearchDestination`) instead of returning `Failure`. A withdrawal or an
/// engagement ordered earlier in the same turn has already taken the unit, and
/// `can_be_ordered` keeps the tree from resetting a route. No RNG is used: the walk is
/// reproducible, and two scouts at equal distance resolve by their id order.
pub(super) fn scout_resources(blackboard: &mut AiBlackboard, outbox: &mut Outbox) -> Status {
    // A scout is reconnaissance, not a raider: it never walks toward visible enemies.
    let resources = safe_recon_cells(blackboard, unmined_resources(blackboard));

    let scouts: Vec<ViewUnit> = blackboard
        .own_units()
        .iter()
        .filter(|unit| unit.unit_type == UnitType::Scout && heuristics::can_be_ordered(unit))
        .cloned()
        .collect();

    // Cycle 4/`TaskExplore`: with no known deposit the scout explores the map
    // (`IsVisited` of `TaskExplore` is the explored memory, not the resource list).
    if resources.is_empty() {
        let mut produced = 0;

        for scout in scouts {
            if let Some(destination) = explore_destination(blackboard, &scout) {
                if issue_explore_move(blackboard, outbox, &scout, destination) == Status::Success {
                    produced += 1;
                }
            }
        }

        return if produced > 0 {
            Status::Success
        } else {
            Status::Failure
        };
    }

    let mut taken: Vec<Point> = Vec::new();
    let mut produced = 0;

    for scout in scouts {
        let mut best: Vec<(i16, i16, i16, Point)> = resources
            .iter()
            .filter(|cell| !taken.contains(*cell))
            .map(|cell| {
                (
                    blackboard::chebyshev(scout.grid, *cell),
                    cell.x,
                    cell.y,
                    *cell,
                )
            })
            .collect();

        best.sort_by_key(|(distance, x, y, _)| (*distance, *x, *y));

        let Some((_, _, _, destination)) = best.first().copied() else {
            break;
        };

        if destination == scout.grid {
            taken.push(destination);
            continue;
        }

        if already_issued(blackboard, &scout, UnitOrder::Move, destination)
            || move_issued_this_turn(blackboard, &scout)
        {
            taken.push(destination);
            continue;
        }

        let source = OrderSource::from_view(&scout);

        if let Some(command) = move_order_from_source(&source, UnitId(scout.id), destination) {
            outbox.push(command);
            blackboard.mark_issued(UnitId(scout.id), UnitOrder::Move, destination);
            taken.push(destination);
            produced += 1;
        }
    }

    if produced > 0 {
        Status::Success
    } else {
        Status::Failure
    }
}
