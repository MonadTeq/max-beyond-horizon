//! Action catalogue, its dispatch and the basic leaf orders (retreat, attack, scout).
//!
//! Split from `tree` under HR-2.2; behaviour-neutral.

use super::*;

/// A leaf that writes commands into the blackboard's outbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Pulls own mobile units out of the reach of a close enemy (§4.6.8 "отход при угрозе").
    RetreatFromThreat {
        /// Chebyshev radius that counts as "close".
        radius: i16,
        /// Cells to step away.
        steps: i16,
    },
    /// Attacks the nearest visible enemy with every armed unit in range.
    AttackNearestEnemy {
        /// Chebyshev range of the engagement.
        max_range: i16,
    },
    /// Sends the nearest idle mobile unit to the nearest visible resource
    /// (§4.6.8 "scout к ближайшему видимому ресурсу").
    ScoutNearestResource,
    /// Keeps the current orders (nothing to do).
    HoldPosition,
    /// Requests the end of the turn.
    EndTurn,
    /// Pulls every unit standing on a lethal cell to the ring cell with the lowest
    /// threat sum and the largest Chebyshev distance from the nearest enemy (§3.3).
    RetreatByRings {
        /// Chebyshev radius of the "close enemy" condition.
        radius: i16,
        /// Chebyshev ring the withdrawal steps onto.
        steps: i16,
    },
    /// Cycle 6: cancels the dead `MoveToAttack` of an armed unit (`ORDER_SENTRY`), so the
    /// next tick's combat branches can order it again. Without the branch the unit keeps
    /// the dead order and never acts again (the long soak's parked army).
    ReleaseStaleAttacks,
    /// Engages the best-scored visible enemy (analyst's `P(t)`, §3.5) with every armed
    /// unit that can reach the approach bound.
    EngagePriorityTarget {
        /// Chebyshev range of the engagement.
        max_range: i16,
        /// Required damage in quarters of the target's hits (`5` — the oracle's 5/4).
        demand_quarters: i32,
        /// Cycle 6: the weapon-reach test is Euclidean.
        euclidean: bool,
    },
    /// Marches the armed group onto the firing ring of the nearest visible enemy it
    /// cannot shoot yet — the tree's approach phase, so that a battle starts even when
    /// the opponent does not walk into the slot.
    AdvanceOnEnemy {
        /// Chebyshev range of the engagement (the bound that caps the march's reach).
        max_range: i16,
        /// Cycle 4: with no visible enemy, keep marching to the last sighting.
        remember: bool,
        /// Cycle 4: with nothing seen at all, sweep the map waypoints.
        search: bool,
        /// Cycle 4: armed units the group must have before the sweep starts.
        gather: u32,
        /// Cycle 6: spend a reached sighting and let the sweep take over.
        release: bool,
    },
    /// Cycle 4: concentrate the whole army on the enemy complex and finish the match —
    /// the base and its key units first (§3.5 `P(t)` order). A unit already in weapon
    /// reach fires; every other armed unit marches to the standoff ring of the target,
    /// so the army arrives together instead of trickling in.
    FinishOff {
        /// How many times the enemy's visible military value the own army must be worth.
        ratio: i32,
        /// Cycle 6: the weapon-reach test is Euclidean.
        euclidean: bool,
    },
    /// Cycle 5: buy the cheapest affordable attribute upgrade of the strategy's
    /// [`StrategyProfile::upgrades`] list — packet 10 (the type's 13 new attributes) and
    /// packet 09 (the new team gold and `stats_gold_spent_on_upgrades`), exactly the two
    /// packets the upgrade screen commits. The tree pays the **displayed** (human menu)
    /// price; the built-in AI's difficulty discount is not visible in `PlayerView`.
    BuyUpgrade {
        /// The strategy whose list is the purchase plan.
        profile: StrategyProfile,
    },
    /// Releases a finished construction (`ORDER_ACTIVATE`): a produced unit leaves its
    /// factory, a constructor leaves a completed site.
    ReleaseFinishedWork {
        /// Cycle-3 fix 2: pick the exit cell on the surface the released unit travels
        /// (`false` — the cycle-2 land-only picker).
        surface_exit: bool,
    },
    /// `ORDER_BUILD` (`08/P4`) on an idle factory: queues one unit of the role the
    /// strategy's weights prefer among the factory's `BUILDABLE` list.
    ProduceUnit {
        /// Role of the unit the factory queues (the type follows the factory's
        /// `BUILDABLE` list and the profile's multipliers).
        role: UnitRole,
        /// The strategy the factory works for (production weights, §2.1).
        profile: StrategyProfile,
    },
    /// `ORDER_NEW_ALLOCATE` (`08/P5`) for every own mine — the raw/fuel/gold split.
    AllocateMining {
        /// Cycle 4: allocate a mine whose window carries no visible deposit.
        fallback: bool,
    },
    /// `ORDER_BUILD` (`08/P4`) of a building on the best Chebyshev site: the mine site
    /// score `E_mine` for a mining station, `E_build` for everything else.
    BuildBuilding {
        /// Building type to place.
        unit_type: UnitType,
    },
    /// Sends the lowest-id idle surveyor to a known deposit whose 3×3 window still
    /// has an unsurveyed cell, or to the nearest unscouted ring when `explore` is on
    /// (§3.4/§3.6; `TaskSurvey::Execute`/`FindDestination`).
    SurveyResource {
        /// Explore the unscouted frontier when no known deposit needs survey work.
        explore: bool,
    },
    /// Sends every idle **scout** to the nearest resource cell no own mine covers, one
    /// scout per cell in Chebyshev order, or explores the unscouted frontier when no
    /// deposit is known (§1.3: the horde's reconnaissance, `TaskExplore`).
    ScoutResources,
}

/// Runs an action; `Success` means "orders were produced" (except [`Action::HoldPosition`]
/// and [`Action::EndTurn`], which succeed without orders by design).
pub fn execute(action: Action, blackboard: &mut AiBlackboard) -> BtStatus {
    match action {
        Action::RetreatFromThreat { radius, steps } => retreat(blackboard, radius, steps),
        Action::AttackNearestEnemy { max_range } => attack(blackboard, max_range),
        Action::ScoutNearestResource => scout(blackboard),
        Action::HoldPosition => BtStatus::Success,
        Action::EndTurn => {
            blackboard.request_end_turn();

            BtStatus::Success
        }
        Action::RetreatByRings { radius, steps } => retreat_by_rings(blackboard, radius, steps),
        Action::ReleaseStaleAttacks => release_stale_attacks(blackboard),
        Action::EngagePriorityTarget {
            max_range,
            demand_quarters,
            euclidean,
        } => engage_priority_target(blackboard, max_range, demand_quarters, euclidean),
        Action::AdvanceOnEnemy {
            max_range,
            remember,
            search,
            gather,
            release,
        } => advance_on_enemy(blackboard, max_range, remember, search, gather, release),
        Action::FinishOff { ratio, euclidean } => finish_off(blackboard, ratio, euclidean),
        Action::BuyUpgrade { profile } => buy_upgrade(blackboard, &profile),
        Action::ReleaseFinishedWork { surface_exit } => {
            release_finished_work(blackboard, surface_exit)
        }
        Action::ProduceUnit { role, profile } => produce_unit(blackboard, role, &profile),
        Action::AllocateMining { fallback } => allocate_mining(blackboard, fallback),
        Action::BuildBuilding { unit_type } => build_building(blackboard, unit_type),
        Action::SurveyResource { explore } => survey_resource(blackboard, explore),
        Action::ScoutResources => scout_resources(blackboard),
    }
}

/// [`Action::ReleaseStaleAttacks`]: order every armed unit with a dead attack back to
/// `ORDER_SENTRY`.
///
/// A plain `Sentry` clears the dead `MoveToAttack` without moving the unit; the next
/// tick's engagement/advance branches (`can_be_ordered` is true for a sentry) can give
/// it a real order. The oracle's own `TaskAttackReserve::EndTurn` recycles idle units the
/// same way (`taskattackreserve.cpp:234`).
fn release_stale_attacks(blackboard: &mut AiBlackboard) -> BtStatus {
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

        blackboard.push_command(command);
        blackboard.mark_issued(UnitId(unit.id), UnitOrder::Sentry, unit.grid);
        produced += 1;
    }

    if produced > 0 {
        BtStatus::Success
    } else {
        BtStatus::Failure
    }
}

/// [`Action::RetreatFromThreat`]: steps own units away from the closest visible enemy.
fn retreat(blackboard: &mut AiBlackboard, radius: i16, steps: i16) -> BtStatus {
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
            blackboard.push_command(command);
            blackboard.mark_issued(UnitId(unit.id), UnitOrder::Move, destination);
            produced += 1;
        }
    }

    if produced > 0 {
        BtStatus::Success
    } else {
        BtStatus::Failure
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

/// [`Action::AttackNearestEnemy`]: each armed unit in range attacks its nearest enemy.
fn attack(blackboard: &mut AiBlackboard, max_range: i16) -> BtStatus {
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

        blackboard.push_command(command);
        blackboard.mark_issued(UnitId(unit.id), UnitOrder::MoveToAttack, enemy.grid);
        produced += 1;
    }

    if produced > 0 {
        BtStatus::Success
    } else {
        BtStatus::Failure
    }
}

/// The nearest visible enemy within `max_range` (ties: lower id — the view's order).
fn nearest_enemy<'a>(
    unit: &ViewUnit,
    enemies: &'a [ViewEnemyUnit],
    max_range: i16,
) -> Option<&'a ViewEnemyUnit> {
    enemies
        .iter()
        .filter(|enemy| super::blackboard::chebyshev(unit.grid, enemy.grid) <= max_range)
        .min_by_key(|enemy| {
            (
                super::blackboard::chebyshev(unit.grid, enemy.grid),
                enemy.id,
            )
        })
}

/// [`Action::ScoutNearestResource`]: one idle mobile unit walks to the nearest visible
/// resource cell.
///
/// The **nearest** resource wins; equally near cells are the driver's die (RNG), so the
/// reference strategy exercises the seeded generator without touching the simulation's
/// one (§4.6.6).
fn scout(blackboard: &mut AiBlackboard) -> BtStatus {
    let Some(view) = blackboard.view() else {
        return BtStatus::Failure;
    };

    let resources: Vec<Point> = view
        .map
        .resources
        .iter()
        .filter(|resource| resource.amount > 0)
        .map(|resource| Point::new(resource.x, resource.y))
        .collect();

    if resources.is_empty() {
        return BtStatus::Failure;
    }

    let unit = blackboard
        .own_mobile_units()
        .into_iter()
        .filter(|unit| can_be_ordered(unit))
        .min_by_key(|unit| unit.id)
        .cloned();

    let Some(unit) = unit else {
        return BtStatus::Failure;
    };

    // The nearest ring of resource cells: distance first, cell order second, the die last.
    let mut best: Vec<(i16, Point)> = resources
        .iter()
        .map(|cell| (super::blackboard::chebyshev(unit.grid, *cell), *cell))
        .collect();

    best.sort_by_key(|(distance, cell)| (*distance, cell.x, cell.y));

    let Some(first) = best.first().copied() else {
        return BtStatus::Failure;
    };
    let ring: Vec<Point> = best
        .iter()
        .filter(|(distance, _)| *distance == first.0)
        .map(|(_, cell)| *cell)
        .collect();

    let index = blackboard.rng_mut().choose_index(ring.len()).unwrap_or(0);
    let destination = ring[index];

    if destination == unit.grid {
        return BtStatus::Failure;
    }

    if already_issued(blackboard, &unit, UnitOrder::Move, destination)
        || move_issued_this_turn(blackboard, &unit)
    {
        return BtStatus::Failure;
    }

    let source = OrderSource::from_view(&unit);

    match move_order_from_source(&source, UnitId(unit.id), destination) {
        Some(command) => {
            blackboard.push_command(command);
            blackboard.mark_issued(UnitId(unit.id), UnitOrder::Move, destination);

            BtStatus::Success
        }
        None => BtStatus::Failure,
    }
}

/// [`Action::RetreatByRings`]: pull lethal-cell units to the best Chebyshev ring cell.
///
/// The candidate ring is `steps` away; the choice is the minimal threat sum `T(c)`,
/// then the maximal Chebyshev distance from the nearest enemy, then the cell order
/// (§3.3). The RNG is not used: a withdrawal is reproducible.
fn retreat_by_rings(blackboard: &mut AiBlackboard, radius: i16, steps: i16) -> BtStatus {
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
            blackboard.push_command(command);
            blackboard.mark_issued(UnitId(unit.id), UnitOrder::Move, destination);
            produced += 1;
        }
    }

    if produced > 0 {
        BtStatus::Success
    } else {
        BtStatus::Failure
    }
}
