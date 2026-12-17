//! Basic action functions and their playact leaves (retreat, attack, scout, end turn).
//!
//! Split from `tree` under HR-2.2; behaviour-neutral. The action functions write the
//! commands into the staged outbox; the `*_leaf` constructors are the named playact
//! leaves that wrap them (`playact-adoption.md` §1.1/§1.2).

use super::*;

/// Nodes the tree is data: the held leaf succeeds without producing an order.
pub fn hold_position_leaf() -> BoxedNode<AiBlackboard> {
    Box::new(playact::Succeed::<AiBlackboard>::new().with_name("HoldPosition"))
}

/// The end-of-turn action leaf: asks the host to close the turn.
pub fn end_turn_leaf() -> BoxedNode<AiBlackboard> {
    action_leaf("EndTurn", end_turn)
}

/// Writes the end-of-turn request into the world.
fn end_turn(blackboard: &mut AiBlackboard, _outbox: &mut Outbox) -> Status {
    blackboard.request_end_turn();

    Status::Success
}

/// Pulls own mobile units out of a close enemy's reach.
pub fn retreat_from_threat_leaf(radius: i16, steps: i16) -> BoxedNode<AiBlackboard> {
    action_leaf("RetreatFromThreat", move |blackboard, outbox| {
        retreat(blackboard, outbox, radius, steps)
    })
}

/// Attacks the nearest visible enemy with every armed unit in range.
pub fn attack_nearest_enemy_leaf(max_range: i16) -> BoxedNode<AiBlackboard> {
    action_leaf("AttackNearestEnemy", move |blackboard, outbox| {
        attack(blackboard, outbox, max_range)
    })
}

/// Sends the nearest idle mobile unit to the nearest visible resource.
pub fn scout_nearest_resource_leaf() -> BoxedNode<AiBlackboard> {
    action_leaf("ScoutNearestResource", |blackboard, outbox| {
        scout(blackboard, outbox)
    })
}

/// Pulls every unit standing on a lethal cell to the best Chebyshev ring cell.
pub fn retreat_by_rings_leaf(radius: i16, steps: i16) -> BoxedNode<AiBlackboard> {
    action_leaf("RetreatByRings", move |blackboard, outbox| {
        retreat_by_rings(blackboard, outbox, radius, steps)
    })
}

/// Cycle 6: cancels the dead `MoveToAttack` of an armed unit (`ORDER_SENTRY`).
pub fn release_stale_attacks_leaf() -> BoxedNode<AiBlackboard> {
    action_leaf("ReleaseStaleAttacks", release_stale_attacks)
}

/// [`release_stale_attacks`]: order every armed unit with a dead attack back to
/// `ORDER_SENTRY`.
///
/// A plain `Sentry` clears the dead `MoveToAttack` without moving the unit; the next
/// tick's engagement/advance branches (`can_be_ordered` is true for a sentry) can give
/// it a real order. The oracle's own `TaskAttackReserve::EndTurn` recycles idle units the
/// same way (`taskattackreserve.cpp:234`).
fn release_stale_attacks(blackboard: &mut AiBlackboard, outbox: &mut Outbox) -> Status {
    let units: Vec<ViewUnit> = armed_units(blackboard)
        .into_iter()
        .filter(|unit| attack_order_is_stale(blackboard, unit))
        .collect();
    let mut produced = 0;

    for unit in units {
        if already_issued(blackboard, &unit, UnitOrder::Sentry, unit.grid) {
            continue;
        }

        let source = OrderSource::from_view(&unit);
        let Some(command) = order_from_source(
            &source,
            UnitId(unit.id),
            UnitOrder::Sentry,
            UnitOrderState::Init,
            source.disabled_reaction_fire,
        ) else {
            continue;
        };

        outbox.push(command);
        blackboard.mark_issued(UnitId(unit.id), UnitOrder::Sentry, unit.grid);
        produced += 1;
    }

    if produced > 0 {
        Status::Success
    } else {
        Status::Failure
    }
}

/// [`retreat_from_threat_leaf`]: steps own units away from the closest visible enemy.
fn retreat(blackboard: &mut AiBlackboard, outbox: &mut Outbox, radius: i16, steps: i16) -> Status {
    let threat = blackboard.threat_map();
    let units: Vec<ViewUnit> = blackboard.own_mobile_units().into_iter().cloned().collect();

    let mut produced = 0;

    for unit in units {
        if !can_be_ordered(&unit) {
            continue;
        }

        let Some((enemy, _)) = threat.threat_at(unit.grid, radius) else {
            continue;
        };

        let Some(destination) = retreat_cell(blackboard, unit.grid, enemy, steps) else {
            continue;
        };

        if already_issued(blackboard, &unit, UnitOrder::Move, destination) {
            continue;
        }

        let source = OrderSource::from_view(&unit);

        if let Some(command) = move_order_from_source(&source, UnitId(unit.id), destination) {
            outbox.push(command);
            blackboard.mark_issued(UnitId(unit.id), UnitOrder::Move, destination);
            produced += 1;
        }
    }

    if produced > 0 {
        Status::Success
    } else {
        Status::Failure
    }
}

/// The cell `steps` away from `enemy`, starting at `from` (clamped to the map).
///
/// The direction is the dominant axis **away** from the enemy; an exact tie picks the
/// driver's die (the only randomness of the reference tree, and the reason the RNG gate
/// is meaningful).
fn retreat_cell(
    blackboard: &mut AiBlackboard,
    from: Point,
    enemy: Point,
    steps: i16,
) -> Option<Point> {
    let dx = i64::from(from.x) - i64::from(enemy.x);
    let dy = i64::from(from.y) - i64::from(enemy.y);

    let (mut step_x, mut step_y) = if dx.abs() == dy.abs() {
        // Exact diagonal: one axis is chosen by the driver's own dice.
        match blackboard.rng_mut().choose_index(2) {
            Some(0) => (dx.signum(), 0),
            Some(_) => (0, dy.signum()),
            None => (0, 0),
        }
    } else if dx.abs() > dy.abs() {
        (dx.signum(), 0)
    } else {
        (0, dy.signum())
    };

    if step_x == 0 && step_y == 0 {
        return None;
    }

    let mut cell = from;
    let steps = steps.max(1);

    for _ in 0..steps {
        let candidate = Point::new(cell.x + step_x as i16, cell.y + step_y as i16);

        if candidate.x < 0
            || candidate.y < 0
            || candidate.x >= MAP_WIDTH
            || candidate.y >= MAP_HEIGHT
        {
            break;
        }

        cell = candidate;

        // Once one axis reaches the map edge, keep sliding along the other one.
        if (step_x < 0 && cell.x == 0) || (step_x > 0 && cell.x == MAP_WIDTH - 1) {
            step_x = 0;
        }
        if (step_y < 0 && cell.y == 0) || (step_y > 0 && cell.y == MAP_HEIGHT - 1) {
            step_y = 0;
        }
    }

    if cell == from {
        None
    } else {
        Some(cell)
    }
}

/// [`attack_nearest_enemy_leaf`]: each armed unit in range attacks its nearest enemy.
fn attack(blackboard: &mut AiBlackboard, outbox: &mut Outbox, max_range: i16) -> Status {
    let enemies: Vec<ViewEnemyUnit> = blackboard.visible_enemies().to_vec();
    let units: Vec<ViewUnit> = blackboard.own_mobile_units().into_iter().cloned().collect();

    let mut produced = 0;

    for unit in units {
        if !can_be_ordered(&unit) || unit.ammo == 0 {
            continue;
        }

        let Some(enemy) = nearest_enemy(&unit, &enemies, max_range) else {
            continue;
        };

        if unit.enemy_unit == Some(enemy.id) {
            continue;
        }

        if already_issued(blackboard, &unit, UnitOrder::MoveToAttack, enemy.grid) {
            continue;
        }

        let mut source = OrderSource::from_view(&unit);
        source.move_to = enemy.grid;
        source.fire_on = enemy.grid;
        source.enemy_unit = Some(UnitId(enemy.id));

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
        blackboard.mark_issued(UnitId(unit.id), UnitOrder::MoveToAttack, enemy.grid);
        produced += 1;
    }

    if produced > 0 {
        Status::Success
    } else {
        Status::Failure
    }
}

/// The nearest visible enemy within `max_range` that the weapon can hit (ties: lower id
/// — the view's order). [`heuristics::can_attack_target`] keeps an anti-air unit from
/// trying to shoot a ground unit it can never damage (`MobileAntiAir` vs a `Scout`,
/// `Access_IsValidAttackTarget`, `access.cpp:1841-1993`).
fn nearest_enemy<'a>(
    unit: &ViewUnit,
    enemies: &'a [ViewEnemyUnit],
    max_range: i16,
) -> Option<&'a ViewEnemyUnit> {
    enemies
        .iter()
        .filter(|enemy| heuristics::can_attack_target(unit.unit_type, enemy.unit_type))
        .filter(|enemy| super::blackboard::chebyshev(unit.grid, enemy.grid) <= max_range)
        .min_by_key(|enemy| {
            (
                super::blackboard::chebyshev(unit.grid, enemy.grid),
                enemy.id,
            )
        })
}

/// [`scout_nearest_resource_leaf`]: one idle mobile unit walks to the nearest visible
/// resource cell.
///
/// The **nearest** resource wins; equally near cells are the driver's die (RNG), so the
/// reference strategy exercises the seeded generator without touching the simulation's
/// one (§4.6.6).
fn scout(blackboard: &mut AiBlackboard, outbox: &mut Outbox) -> Status {
    let Some(view) = blackboard.view() else {
        return Status::Failure;
    };

    let resources: Vec<Point> = view
        .map
        .resources
        .iter()
        .filter(|resource| resource.amount > 0)
        .map(|resource| Point::new(resource.x, resource.y))
        .collect();

    if resources.is_empty() {
        return Status::Failure;
    }

    let unit = blackboard
        .own_mobile_units()
        .into_iter()
        .filter(|unit| can_be_ordered(unit))
        .min_by_key(|unit| unit.id)
        .cloned();

    let Some(unit) = unit else {
        return Status::Failure;
    };

    // The nearest ring of resource cells: distance first, cell order second, the die last.
    let mut best: Vec<(i16, Point)> = resources
        .iter()
        .map(|cell| (super::blackboard::chebyshev(unit.grid, *cell), *cell))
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

/// [`retreat_by_rings_leaf`]: pull lethal-cell units to the best Chebyshev ring cell.
///
/// The candidate ring is `steps` away; the choice is the minimal threat sum `T(c)`,
/// then the maximal Chebyshev distance from the nearest enemy, then the cell order
/// (§3.3). The RNG is not used: a withdrawal is reproducible.
fn retreat_by_rings(
    blackboard: &mut AiBlackboard,
    outbox: &mut Outbox,
    radius: i16,
    steps: i16,
) -> Status {
    let threat = blackboard.threat_map();
    let units: Vec<ViewUnit> = blackboard.own_mobile_units().into_iter().cloned().collect();
    let mut produced = 0;

    for unit in units {
        if !heuristics::can_be_ordered(&unit) {
            continue;
        }

        if threat.threat_at(unit.grid, radius).is_none() {
            continue;
        }

        let current = threat.damage_at(unit.grid);

        if current < i32::from(unit.hits) {
            continue;
        }

        let mut candidates: Vec<(i32, std::cmp::Reverse<i16>, i16, i16, Point)> = Vec::new();

        for cell in heuristics::ring(unit.grid, steps) {
            let danger = threat.damage_at(cell);
            let distance = threat
                .nearest_enemy(cell)
                .map(|enemy| blackboard::chebyshev(cell, enemy))
                .unwrap_or(i16::MAX);

            candidates.push((danger, std::cmp::Reverse(distance), cell.x, cell.y, cell));
        }

        candidates.sort_by_key(|(danger, distance, x, y, _)| (*danger, *distance, *x, *y));

        let Some((danger, _, _, _, destination)) = candidates.first().copied() else {
            continue;
        };

        // No better cell on the ring: standing still beats stepping into the fire.
        if danger >= current || destination == unit.grid {
            continue;
        }

        if already_issued(blackboard, &unit, UnitOrder::Move, destination)
            || move_issued_this_turn(blackboard, &unit)
        {
            continue;
        }

        let source = OrderSource::from_view(&unit);

        if let Some(command) = move_order_from_source(&source, UnitId(unit.id), destination) {
            outbox.push(command);
            blackboard.mark_issued(UnitId(unit.id), UnitOrder::Move, destination);
            produced += 1;
        }
    }

    if produced > 0 {
        Status::Success
    } else {
        Status::Failure
    }
}
