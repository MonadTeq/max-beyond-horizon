//! Combat branches: engagement demand, approach and firing-ring movement.
//!
//! Split from `tree` under HR-2.2; behaviour-neutral.

use super::*;

use crate::bt::utility::{self, Scored};

/// `true` when `cell` is inside the **weapon** reach of `unit`.
///
/// The attack radius is a Euclidean circle (`Access_IsWithinAttackRange`,
/// `access.cpp:409+`; analyst's §3.1 warning: the scan/attack radii are Euclidean, not
/// Chebyshev). The tree used the Chebyshev distance for this test, which is **larger**
/// on the diagonal: it ordered `MoveToAttack` from cells the engine refuses, and the
/// order then sat on the unit for the rest of the match (the long soak's parked army).
/// `max_range` caps the reach with the engagement bound of the profile.
pub(super) fn within_weapon_reach(
    unit: &ViewUnit,
    cell: Point,
    max_range: i16,
    euclidean: bool,
) -> bool {
    let reach = heuristics::reach(unit.unit_type)
        .max(1)
        .min(max_range.max(1));

    if !euclidean {
        // The cycle-5 test: Chebyshev (the cycle-6 before cut).
        return blackboard::chebyshev(unit.grid, cell) <= reach;
    }

    let dx = i32::from(cell.x) - i32::from(unit.grid.x);
    let dy = i32::from(cell.y) - i32::from(unit.grid.y);

    dx * dx + dy * dy <= i32::from(reach) * i32::from(reach)
}

/// `true` when the unit may receive a **combat** order even while it walks.
///
/// Cycle 4: a plain `ORDER_MOVE` march (the approach, or the fog search) is preempted the
/// moment the tree sees a target it can shoot — a search route has no value once an enemy
/// is in reach, and the order machine keeps the old route until a new packet arrives.
/// A unit that is already `MoveToAttack`/`MoveToUnit` keeps its order (re-packetting a
/// running attack would reset it every tick). An in-flight shot (`Fire`) keeps it too:
/// cancelling the order would drop the live attack pin while the target stays pinned.
pub(super) fn can_be_redirected(unit: &ViewUnit) -> bool {
    unit.hits > 0
        && unit.flags & unit_flags::STATIONARY == 0
        && !unit.in_transit
        && !matches!(
            unit.orders,
            UnitOrder::MoveToAttack | UnitOrder::MoveToUnit | UnitOrder::Fire
        )
}

/// [`engage_priority_target_leaf`] and [`can_engage_leaf`]: the engagement the
/// group accepts, or `None`.
///
/// "Can reach the target" is the **weapon** reach of the attacker
/// ([`heuristics::reach`], `ATTRIB_RANGE + ATTRIB_ATTACK_RADIUS`), clamped to the
/// strategy's engagement bound: the order machine only fires from its own range, and a
/// `ORDER_MOVE_TO_ATTACK` far outside it is cancelled by the pursuit phase. The demand
/// rule is the oracle's `TaskKillUnit::UpdateDemand`: the projected damage of every
/// attacker that can reach the target must cover `hits × demand_quarters/4`
/// (`combat.rs:305-356`). A group that only stands on lethal cells is refused — this is
/// the practice "a lone unit does not charge into a threat" ([`ThreatMap::is_lethal_for`]).
pub(super) fn pick_engagement(
    blackboard: &AiBlackboard,
    max_range: i16,
    demand_quarters: i32,
    euclidean: bool,
) -> Option<Engagement> {
    let enemies = blackboard.visible_enemies();

    if enemies.is_empty() {
        return None;
    }

    let attackers = armed_units(blackboard);

    if attackers.is_empty() {
        return None;
    }

    let demand = demand_quarters.max(1);
    let threat = blackboard.threat_map();
    let mut candidates: Vec<Scored<Engagement>> = Vec::new();
    let weights = blackboard.value_weights();

    for enemy in enemies {
        let target_hits = enemy
            .hits
            .map(i32::from)
            .unwrap_or_else(|| heuristics::hits(enemy.unit_type));
        let in_range: Vec<ViewUnit> = attackers
            .iter()
            .filter(|unit| within_weapon_reach(unit, enemy.grid, max_range, euclidean))
            .filter(|unit| heuristics::can_attack_target(unit.unit_type, enemy.unit_type))
            .cloned()
            .collect();

        if in_range.is_empty() {
            continue;
        }

        let projected: i32 = in_range
            .iter()
            .map(|unit| heuristics::damage(unit.unit_type))
            .sum();

        // `required_damage` of the oracle, integer form: projected ≥ hits × demand/4.
        if projected * 4 < target_hits * demand {
            continue;
        }

        // Every attacker in a lethal cell: the group is not ready, hold and withdraw.
        if in_range.iter().all(|unit| threat.is_lethal_for(unit)) {
            continue;
        }

        let anchor = in_range
            .iter()
            .min_by_key(|unit| (blackboard::chebyshev(unit.grid, enemy.grid), unit.id))?;
        let features = heuristics::target_features(
            anchor,
            enemy.unit_type,
            enemy.grid,
            target_hits,
            projected,
        );

        candidates.push(Scored {
            utility: utility::UtilityScore::target(features),
            value: Engagement {
                target: enemy.clone(),
                attackers: in_range,
            },
        });
    }

    // The `UtilitySelector` ranks the feasible engagements by the value function's
    // `P(t)` under the active weights; the scan order of the view is the tie order,
    // exactly as the former strict `>` scan.
    utility::pick(weights, candidates)
}

/// One engagement the group accepts.
#[derive(Debug, Clone)]
pub(super) struct Engagement {
    /// The visible enemy the group attacks.
    target: ViewEnemyUnit,
    /// The armed units that can reach the target.
    attackers: Vec<ViewUnit>,
}

/// One march the group accepts: the cell to close on and the units that walk there.
#[derive(Debug, Clone)]
pub(super) struct Advance {
    /// The cell the group marches to (a visible enemy, the last sighting, or the search
    /// point when nothing has been seen at all).
    cell: Point,
    /// The armed units that can still receive the order.
    units: Vec<ViewUnit>,
    /// Cycle 4: the march is a **search** — nothing is known, so the group walks onto the
    /// search point itself instead of the firing ring of a known enemy.
    search: bool,
}

/// [`can_advance_leaf`]/[`advance_on_enemy_leaf`]: the cell the group marches to,
/// or `None` when there is nothing to approach.
///
/// The approach is the oracle's `ADVANCE` phase of `TaskAttack` (`combat.rs:1490-1654`):
/// the tree had no such branch, so a slot whose enemy stayed out of its weapon range
/// never fought at all — the passivity measured on the `Defensive` and the long scenario
/// of cycle 3.
///
/// The march is accepted only when the group has **no accepted engagement**
/// ([`pick_engagement`]): an enemy the group already refuses (the demand rule) makes the
/// group hold instead of charging. If some candidate already has the enemy in weapon
/// reach but the group declined it, the march is refused too — that would be the same
/// suicide the demand rule just avoided. Enemies are filtered by the surface the unit can
/// reach ([`heuristics::reaches_surface`]), so a land group does not march into the sea
/// after a hull.
///
/// Cycle 4 (`remember`): with nothing visible the group keeps marching to the cell where
/// it **last saw** an enemy ([`AiBlackboard::nearest_sighting`]). This is the fog-safe
/// continuation of the approach: the full-observation run always had a visible target to
/// follow, the `FogOfWar` run stopped dead the moment the enemy left the scan coverage.
pub(super) fn pick_advance(
    blackboard: &AiBlackboard,
    max_range: i16,
    demand_quarters: i32,
    remember: bool,
    search: bool,
    gather: u32,
    release: bool,
) -> Option<Advance> {
    if pick_engagement(blackboard, max_range, demand_quarters, release).is_some() {
        return None;
    }

    // Support: a march is a raid, and a raid must be a formed group, not one unit (nor a
    // token group with members that cannot even hit the target). The fog search has
    // always required `gather` armed units; the visible and remembered targets use the
    // same rule, counted over the units that can actually attack the target type.
    let army = armed_units(blackboard);
    let candidates: Vec<ViewUnit> = army
        .iter()
        .filter(|unit| {
            heuristics::can_be_ordered(unit) || (release && attack_order_is_stale(blackboard, unit))
        })
        .filter(|unit| unit.ammo > 0)
        .filter(|unit| !blackboard.threat_map().is_lethal_for(unit))
        .cloned()
        .collect();

    if candidates.is_empty() {
        return None;
    }

    let enemies = blackboard.visible_enemies();

    if enemies.is_empty() {
        // Cycle 4: nothing visible — follow the last sighting when the profile allows it.
        if !remember {
            return None;
        }

        let mut best: Option<(i16, i16, i16, u16, Point, UnitType)> = None;

        for (id, seen) in blackboard.seen_enemies() {
            if support_units(&army, seen.unit_type).count() < gather as usize {
                continue;
            }

            let Some(distance) = support_units(&candidates, seen.unit_type)
                .map(|unit| blackboard::chebyshev(unit.grid, seen.cell))
                .min()
            else {
                continue;
            };

            let key = (distance, seen.cell.x, seen.cell.y, *id);
            let current = best.map(|(d, x, y, i, _, _)| (d, x, y, i));

            if current.is_none_or(|current| key < current) {
                best = Some((key.0, key.1, key.2, key.3, seen.cell, seen.unit_type));
            }
        }

        if let Some((_, _, _, _, cell, unit_type)) = best {
            // Cycle 6: a sighting is a lead, not a destination. Once the whole group
            // stands within its engagement reach of the last-seen cell and still sees
            // nothing, the lead is spent — fall through to the waypoint sweep instead of
            // holding at the memory for the rest of the match. Without `release` the
            // cycle-5 tree keeps the group at the cell forever (the long-soak
            // before-cut).
            let reached = release
                && support_units(&candidates, unit_type)
                    .all(|unit| blackboard::chebyshev(unit.grid, cell) <= max_range.max(1));

            if !reached {
                return Some(Advance {
                    cell,
                    units: support_units(&candidates, unit_type).cloned().collect(),
                    search: false,
                });
            }
        }

        // Nothing has ever been seen: the group **searches** the waypoints of the fog.
        // Under `FogOfWar` a unit only scans while it has a movement order
        // (`GameState::scan_radius`), so an army that waits at the base never sees
        // anything — the full-observation tree never faced this because the enemy was
        // always in the view. Marching the formed army over the map turns the passive fog
        // tree into a searching one; the march stops as soon as a real enemy is seen and
        // the endgame takes over once the army has the advantage. A defensive profile
        // keeps the turtle: it holds its base and lets the enemy come to it.
        if !search || (army.len() as u32) < gather {
            return None;
        }

        let search = search_point(blackboard, &candidates, max_range.max(1))?;

        return Some(Advance {
            cell: search,
            units: candidates,
            search: true,
        });
    }

    // The nearest enemy the gathered group can actually hit, ties by id.
    let mut best: Option<(i16, u16, &ViewEnemyUnit)> = None;

    for enemy in enemies {
        if support_units(&army, enemy.unit_type).count() < gather as usize {
            continue;
        }

        let Some(distance) = support_units(&candidates, enemy.unit_type)
            .map(|unit| blackboard::chebyshev(unit.grid, enemy.grid))
            .min()
        else {
            continue;
        };

        if best
            .as_ref()
            .is_none_or(|(current, id, _)| (distance, enemy.id) < (*current, *id))
        {
            best = Some((distance, enemy.id, enemy));
        }
    }

    let (_, _, target) = best?;

    // One of the candidates already has the target in weapon reach: the group saw it and
    // refused it, so it holds.
    let in_reach = support_units(&candidates, target.unit_type)
        .any(|unit| within_weapon_reach(unit, target.grid, max_range, release));

    if in_reach {
        return None;
    }

    Some(Advance {
        cell: target.grid,
        units: support_units(&candidates, target.unit_type)
            .cloned()
            .collect(),
        search: false,
    })
}

/// The units of `units` whose weapon can hit `target` (`can_attack_target`).
fn support_units<'a>(
    units: &'a [ViewUnit],
    target: UnitType,
) -> impl Iterator<Item = &'a ViewUnit> + 'a {
    units
        .iter()
        .filter(move |unit| heuristics::can_attack_target(unit.unit_type, target))
}

/// A free cell on the firing ring of `enemy`: `standoff..=reach` away (Chebyshev) and on
/// the surface `unit` travels. Nearest to the unit first, then the cell order.
///
/// The ring is inside the weapon reach on purpose: the order machine fires from
/// `ATTRIB_RANGE`, and a `Move` to a cell outside it would only walk the unit into the
/// enemy's own reach without a shot. Ties are stable (no RNG), so an approach is
/// reproducible.
pub(super) fn standoff_cell(
    blackboard: &AiBlackboard,
    unit: &ViewUnit,
    enemy: Point,
    standoff: i16,
    reach: i16,
    euclidean: bool,
) -> Option<Point> {
    let view = blackboard.view()?;
    let surface = heuristics::surface_of(unit.unit_type);
    let mut cells: Vec<(i16, i16, i16, Point)> = Vec::new();

    for radius in standoff.max(1)..=reach.max(standoff) {
        for cell in heuristics::ring(enemy, radius) {
            if cell == unit.grid {
                continue;
            }

            // The firing position must be inside the **Euclidean** weapon circle: a
            // diagonal cell of the Chebyshev ring at `reach` is `reach·√2` away and the
            // engine refuses to fire from it (the same warning as `within_weapon_reach`).
            // The cycle-6 before cut keeps the cycle-5 Chebyshev ring.
            if euclidean {
                let dx = i32::from(cell.x) - i32::from(enemy.x);
                let dy = i32::from(cell.y) - i32::from(enemy.y);

                if dx * dx + dy * dy > i32::from(reach.max(1)) * i32::from(reach.max(1)) {
                    continue;
                }
            }

            let fits = match surface {
                1 => heuristics::is_water(view, cell),
                2 => heuristics::is_land(view, cell) || heuristics::is_water(view, cell),
                _ => heuristics::is_land(view, cell),
            };

            if !fits || heuristics::unit_on_cell(view, cell) {
                continue;
            }

            cells.push((blackboard::chebyshev(unit.grid, cell), cell.x, cell.y, cell));
        }
    }

    cells.sort_by_key(|(distance, x, y, _)| (*distance, *x, *y));
    cells.first().map(|(_, _, _, cell)| *cell)
}

/// How far the fog sweep looks for a cell of the unit's own surface around its
/// waypoint (Chebyshev cells).
///
/// The waypoints are geometric guesses (the map centre and the far corners), so a
/// waypoint may fall on water or under a unit. Before this spread the land group
/// only looked at the firing ring of the waypoint; on a lake the whole ring was
/// water, every tank got no destination and the army stood at its base while the
/// missiles walked — the live defect "the combat units never move". The cap keeps
/// the scan bounded on a fully water map; the nearest land cell is normally a few
/// rings away.
const SEARCH_SURFACE_SPREAD: i16 = 64;

/// Cycle 4: the destination of a **search** march — the search cell itself when the unit
/// can stand there (matching surface, no unit), else its firing ring.
///
/// The ordinary approach stops on the ring around a known enemy; a search walks onto the
/// point, so the group actually sweeps the map instead of stopping five cells short of it
/// (`GameState::scan_radius`: a unit only scans while it has a movement order).
///
/// A waypoint on water (or under a unit) is not standable: the sweep then walks to the
/// nearest cell of the unit's **own surface** around the waypoint. The first ring with a
/// valid cell wins, so the unit heads for the shore closest to the waypoint; ties inside
/// the ring go to the cell nearest to the unit. Without this fallback a land army whose
/// waypoint was a lake got no destination at all and never moved (nor scanned).
fn search_destination(
    blackboard: &AiBlackboard,
    unit: &ViewUnit,
    cell: Point,
    reach: i16,
    euclidean: bool,
) -> Option<Point> {
    let view = blackboard.view()?;
    let surface = heuristics::surface_of(unit.unit_type);
    let fits = |cell: Point| match surface {
        1 => heuristics::is_water(view, cell),
        2 => heuristics::is_land(view, cell) || heuristics::is_water(view, cell),
        _ => heuristics::is_land(view, cell),
    };

    if fits(cell) && !heuristics::unit_on_cell(view, cell) {
        return Some(cell);
    }

    let mut best: Option<(i16, i16, i16, Point)> = None;

    for radius in 1..=SEARCH_SURFACE_SPREAD {
        for candidate in heuristics::ring(cell, radius) {
            if !fits(candidate) || heuristics::unit_on_cell(view, candidate) {
                continue;
            }

            let key = (
                blackboard::chebyshev(unit.grid, candidate),
                candidate.x,
                candidate.y,
            );

            if best
                .as_ref()
                .is_none_or(|(distance, x, y, _)| (key.0, key.1, key.2) < (*distance, *x, *y))
            {
                best = Some((key.0, key.1, key.2, candidate));
            }
        }

        if best.is_some() {
            break;
        }
    }

    if let Some((_, _, _, destination)) = best {
        return Some(destination);
    }

    let standoff = (reach - 1).max(1);

    standoff_cell(blackboard, unit, cell, standoff, reach, euclidean)
}

/// Cycle 4: the waypoints of the fog search, in a fixed order.
///
/// The map centre is the least-information first guess; then the three corners farthest
/// from the own hub — the side of the map a base is usually on. The group walks to the
/// first waypoint no candidate has reached yet (within the engagement bound), so a map
/// that hides its enemy is swept instead of abandoned. Everything is a pure function of
/// the own hub, so the search is deterministic and seed-independent.
fn search_point(blackboard: &AiBlackboard, candidates: &[ViewUnit], reach: i16) -> Option<Point> {
    let hub = blackboard.hub();
    let half_x = i32::from(MAP_WIDTH) / 2;
    let half_y = i32::from(MAP_HEIGHT) / 2;
    let far_x = if i32::from(hub.x) <= half_x {
        MAP_WIDTH - 4
    } else {
        3
    };
    let far_y = if i32::from(hub.y) <= half_y {
        MAP_HEIGHT - 4
    } else {
        3
    };
    let near_x = if far_x > MAP_WIDTH / 2 {
        3
    } else {
        MAP_WIDTH - 4
    };
    let near_y = if far_y > MAP_HEIGHT / 2 {
        3
    } else {
        MAP_HEIGHT - 4
    };
    let waypoints = [
        Point::new(MAP_WIDTH / 2, MAP_HEIGHT / 2),
        Point::new(far_x, far_y),
        Point::new(far_x, near_y),
        Point::new(near_x, far_y),
    ];

    waypoints.into_iter().find(|cell| {
        candidates
            .iter()
            .any(|unit| blackboard::chebyshev(unit.grid, *cell) > reach)
    })
}

/// Approaches and attacks the best-scored enemy with every armed unit that can reach.
pub fn engage_priority_target_leaf(
    max_range: i16,
    demand_quarters: i32,
    euclidean: bool,
) -> BoxedNode<AiBlackboard> {
    action_leaf("EngagePriorityTarget", move |blackboard, outbox| {
        engage_priority_target(blackboard, outbox, max_range, demand_quarters, euclidean)
    })
}

/// Approaches and attacks the best-scored enemy.
pub(super) fn engage_priority_target(
    blackboard: &mut AiBlackboard,
    outbox: &mut Outbox,
    max_range: i16,
    demand_quarters: i32,
    euclidean: bool,
) -> Status {
    let Some(engagement) = pick_engagement(blackboard, max_range, demand_quarters, euclidean)
    else {
        return Status::Failure;
    };

    let threat = blackboard.threat_map();
    let mut produced = 0;

    for unit in engagement.attackers {
        // Cycle 4: a visible target preempts a plain march (the fog search); a unit that
        // is already running an attack keeps it.
        if !can_be_redirected(&unit) {
            continue;
        }

        // The practice of the cycle: a unit standing on a lethal cell withdraws
        // (`RetreatByRings`) instead of charging.
        if threat.is_lethal_for(&unit) {
            continue;
        }

        if unit.enemy_unit == Some(engagement.target.id) {
            continue;
        }

        if already_issued(
            blackboard,
            &unit,
            UnitOrder::MoveToAttack,
            engagement.target.grid,
        ) {
            continue;
        }

        let mut source = OrderSource::from_view(&unit);
        source.move_to = engagement.target.grid;
        source.fire_on = engagement.target.grid;
        source.enemy_unit = Some(UnitId(engagement.target.id));

        let Some(command) = order_from_source(
            &source,
            UnitId(unit.id),
            UnitOrder::MoveToAttack,
            UnitOrderState::Init,
            source.disabled_reaction_fire,
        ) else {
            continue;
        };

        outbox.push(command);
        blackboard.mark_issued(
            UnitId(unit.id),
            UnitOrder::MoveToAttack,
            engagement.target.grid,
        );
        produced += 1;
    }

    if produced > 0 {
        Status::Success
    } else {
        Status::Failure
    }
}

/// Marches the armed group to the nearest enemy it cannot shoot yet.
pub fn advance_on_enemy_leaf(
    max_range: i16,
    remember: bool,
    search: bool,
    gather: u32,
    release: bool,
) -> BoxedNode<AiBlackboard> {
    action_leaf("AdvanceOnEnemy", move |blackboard, outbox| {
        advance_on_enemy(
            blackboard, outbox, max_range, remember, search, gather, release,
        )
    })
}

/// The armed group marches to the nearest enemy it cannot shoot yet ([`pick_advance`]).
///
/// The order is `ORDER_MOVE` to a **firing position** on the standoff ring of the enemy:
/// one cell inside the unit's own weapon reach, so the next turn's engagement can fire
/// without another march. The order machine cancels a `ORDER_MOVE_TO_ATTACK` whose
/// target is outside the weapon range (`UnitsManager_PursueEnemy`), and that is exactly
/// the defect a "march to the enemy" branch would hit; the two-step approach (move to
/// the ring, then attack from it) is the shape the oracle's `ADVANCE → ATTACK` phases
/// have (`combat.rs:1490-1654`). A unit on a lethal cell is left to
/// [`retreat_by_rings_leaf`] — the group never charges through fire it cannot survive.
pub(super) fn advance_on_enemy(
    blackboard: &mut AiBlackboard,
    outbox: &mut Outbox,
    max_range: i16,
    remember: bool,
    search: bool,
    gather: u32,
    release: bool,
) -> Status {
    // The demand only feeds the "hold instead of charge" check of `pick_advance`; the
    // branch is entered only when the engage branch refused, so the oracle's demand is
    // the right filter here.
    let Some(advance) = pick_advance(blackboard, max_range, 5, remember, search, gather, release)
    else {
        return Status::Failure;
    };

    let mut produced = 0;

    for unit in advance.units {
        if !(heuristics::can_be_ordered(&unit)
            || (release && attack_order_is_stale(blackboard, &unit)))
        {
            continue;
        }

        let reach = heuristics::reach(unit.unit_type)
            .max(1)
            .min(max_range)
            .max(1);

        // Already in weapon reach of a **visible** enemy: the engagement branch owns it
        // (it refused, so hold). The remembered cell is not an enemy any more — the unit
        // has arrived where it last saw one and holds there. A search cell is not an
        // enemy either: every unit walks onto it.
        if !advance.search && within_weapon_reach(&unit, advance.cell, i16::MAX, release) {
            continue;
        }

        let destination = if advance.search {
            search_destination(blackboard, &unit, advance.cell, reach, release)
        } else {
            let standoff = (reach - 1).max(1);

            standoff_cell(blackboard, &unit, advance.cell, standoff, reach, release)
        };

        let Some(destination) = destination else {
            continue;
        };

        if destination == unit.grid
            || already_issued(blackboard, &unit, UnitOrder::Move, destination)
            || move_issued_this_turn(blackboard, &unit)
        {
            continue;
        }

        let source = OrderSource::from_view(&unit);

        let Some(command) = move_order_from_source(&source, UnitId(unit.id), destination) else {
            continue;
        };

        outbox.push(command);
        blackboard.mark_issued(UnitId(unit.id), UnitOrder::Move, destination);
        produced += 1;
    }

    if produced > 0 {
        Status::Success
    } else {
        Status::Failure
    }
}
