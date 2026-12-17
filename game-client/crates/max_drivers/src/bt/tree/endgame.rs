//! Endgame branch: the finish-off target choice and the army concentration.
//!
//! Split from `tree` under HR-2.2; behaviour-neutral.

use super::*;

use crate::bt::utility;

/// Cycle 4: what the finish-off branch sends the army to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct FinishTarget {
    /// Cell of the target (the corner cell of a building).
    cell: Point,
    /// Type of the target.
    unit_type: UnitType,
    /// Unit id, when the target is currently visible (the attack packet needs it).
    id: Option<u16>,
    /// Whether the target is visible in the current view.
    visible: bool,
    /// Hit points the demand is measured against (`hits` of a spotted unit, else the
    /// type's base hits).
    hits: i32,
}

/// Cycle 4: the own armed military value (Σ `unit_value` of the armed units).
fn army_value(units: &[ViewUnit]) -> i32 {
    units
        .iter()
        .map(|unit| heuristics::unit_value(unit.unit_type))
        .sum()
}

/// Cycle 4: the target of the finish-off branch, or `None` when the branch does not
/// apply — no clear military advantage and no enemy left with a weapon.
///
/// The rule is the owner's cycle-4 threshold: the own army must be worth at least
/// `ratio`× the **visible** enemy army, or the enemy must show no armed unit at all
/// (the second clause is what turns a won battle into a pursuit of the enemy's base and
/// its unarmed builders). The candidate order is `P(t)` (§3.5): an enemy building —
/// visible first, then the one remembered behind the fog — beats a mobile unit, and
/// among buildings the key facilities win. Only observations and the memory feed it.
pub(super) fn finish_target(blackboard: &AiBlackboard, ratio: i32) -> Option<FinishTarget> {
    let attackers = armed_units(blackboard);

    if attackers.is_empty() {
        return None;
    }

    let own = army_value(&attackers);
    let enemy_value: i32 = blackboard
        .visible_enemies()
        .iter()
        .filter(|enemy| !max_core::observer::events::is_mine(enemy.unit_type))
        .filter(|enemy| heuristics::damage(enemy.unit_type) > 0)
        .map(|enemy| heuristics::unit_value(enemy.unit_type))
        .sum();

    if enemy_value > 0 && own < enemy_value.saturating_mul(ratio.max(2)) {
        return None;
    }

    let visible: BTreeSet<u16> = blackboard
        .visible_enemies()
        .iter()
        .map(|enemy| enemy.id)
        .collect();
    let mut candidates: Vec<(utility::UtilityScore, (i16, i16, i16), FinishTarget)> = Vec::new();

    for enemy in blackboard.visible_enemies() {
        let building = heuristics::unit_flags_for(enemy.unit_type) & unit_flags::STATIONARY != 0;

        if !building {
            continue;
        }

        let hits = enemy
            .hits
            .map(i32::from)
            .unwrap_or_else(|| heuristics::hits(enemy.unit_type));

        push_finish_candidate(
            &attackers,
            &mut candidates,
            enemy.grid,
            enemy.unit_type,
            Some(enemy.id),
            true,
            hits,
        );
    }

    for (id, seen) in blackboard.remembered_buildings() {
        if visible.contains(&id) {
            continue;
        }

        push_finish_candidate(
            &attackers,
            &mut candidates,
            seen.cell,
            seen.unit_type,
            None,
            false,
            heuristics::hits(seen.unit_type),
        );
    }

    if candidates.is_empty() {
        // No complex known: finish the units the slot can see (the enemy army is gone,
        // these are the spotters and the builders).
        for enemy in blackboard.visible_enemies() {
            let hits = enemy
                .hits
                .map(i32::from)
                .unwrap_or_else(|| heuristics::hits(enemy.unit_type));

            push_finish_candidate(
                &attackers,
                &mut candidates,
                enemy.grid,
                enemy.unit_type,
                Some(enemy.id),
                true,
                hits,
            );
        }
    }

    // The `UtilitySelector` ranks the targets by the value function's `P(t)` under the
    // active weights. The former key was `(score, x, y, id)` with the maximum winning,
    // so the tie key is ordered ascending and the selector's insertion-order tie-break
    // keeps the same winner.
    utility::pick_with_ties(blackboard.value_weights(), candidates)
}

/// Builds one endgame candidate's `P(t)` features and records it with its tie key.
fn push_finish_candidate(
    attackers: &[ViewUnit],
    candidates: &mut Vec<(utility::UtilityScore, (i16, i16, i16), FinishTarget)>,
    cell: Point,
    unit_type: UnitType,
    id: Option<u16>,
    visible: bool,
    hits: i32,
) {
    // No attacker may target this type at all: the endgame must not march the army at a
    // target none of its weapons can hit (`Access_IsValidAttackTarget`).
    if !attackers
        .iter()
        .any(|unit| heuristics::can_attack_target(unit.unit_type, unit_type))
    {
        return;
    }

    let Some(anchor) = attackers
        .iter()
        .min_by_key(|unit| (blackboard::chebyshev(unit.grid, cell), unit.id))
    else {
        return;
    };
    let projected: i32 = attackers
        .iter()
        .filter(|unit| {
            heuristics::can_attack_target(unit.unit_type, unit_type)
                && blackboard::chebyshev(unit.grid, cell)
                    <= heuristics::reach(unit.unit_type).max(1)
        })
        .map(|unit| heuristics::damage(unit.unit_type))
        .sum();
    let features = heuristics::target_features(anchor, unit_type, cell, hits, projected);
    let tie = (
        cell.x,
        cell.y,
        id.and_then(|id| i16::try_from(id).ok()).unwrap_or(i16::MAX),
    );

    candidates.push((
        utility::UtilityScore::target(features),
        tie,
        FinishTarget {
            cell,
            unit_type,
            id,
            visible,
            hits,
        },
    ));
}

/// Concentrates the army on the enemy complex and attacks it.
pub fn finish_off_leaf(ratio: i32, euclidean: bool) -> BoxedNode<AiBlackboard> {
    action_leaf("FinishOff", move |blackboard, outbox| {
        finish_off(blackboard, outbox, ratio, euclidean)
    })
}

/// [`finish_off_leaf`]: concentrate the army on the enemy complex, attack it.
///
/// A target in weapon reach is fired at (`ORDER_MOVE_TO_ATTACK`); every other armed unit
/// marches to the standoff ring around the target, so the group arrives together. A
/// remembered (not currently visible) complex is approached with a plain `ORDER_MOVE` —
/// the same two-step shape as the approach branch, because the order machine cancels an
/// attack at an enemy the slot cannot see. Units on a lethal cell are left to
/// [`retreat_by_rings_leaf`].
pub(super) fn finish_off(
    blackboard: &mut AiBlackboard,
    outbox: &mut Outbox,
    ratio: i32,
    euclidean: bool,
) -> Status {
    let Some(target) = finish_target(blackboard, ratio) else {
        return Status::Failure;
    };

    let threat = blackboard.threat_map();
    let units = armed_units(blackboard);
    let mut produced = 0;

    for unit in units {
        // The endgame concentrates the army: a plain march is preempted, a running
        // attack is kept.
        if !can_be_redirected(&unit) {
            continue;
        }

        if threat.is_lethal_for(&unit) {
            continue;
        }

        // A unit whose weapon cannot hit the target type is not part of this strike group
        // (an anti-air unit does not march on a ground complex).
        if !heuristics::can_attack_target(unit.unit_type, target.unit_type) {
            continue;
        }

        let reach = heuristics::reach(unit.unit_type).max(1);

        if target.visible && within_weapon_reach(&unit, target.cell, i16::MAX, euclidean) {
            let Some(id) = target.id else {
                continue;
            };

            if unit.enemy_unit == Some(id) {
                continue;
            }

            if already_issued(blackboard, &unit, UnitOrder::MoveToAttack, target.cell) {
                continue;
            }

            let mut source = OrderSource::from_view(&unit);
            source.move_to = target.cell;
            source.fire_on = target.cell;
            source.enemy_unit = Some(UnitId(id));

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
            blackboard.mark_issued(UnitId(unit.id), UnitOrder::MoveToAttack, target.cell);
            produced += 1;

            continue;
        }

        // Outside the reach (or the target is behind the fog): march to the standoff
        // ring of the target cell.
        let standoff = (reach - 1).max(1);
        let Some(destination) =
            standoff_cell(blackboard, &unit, target.cell, standoff, reach, euclidean)
        else {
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
