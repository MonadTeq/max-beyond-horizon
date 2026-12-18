//! Per-type proactive reconnaissance branches of the training tree
//! (`docs/ai/defense-conjuncture-strategy.md` §4, §8.3).
//!
//! Every threat type has one proactive probe branch. The branch takes the type's
//! searcher from [`crate::conjuncture::THREAT_PROFILES`] and orders it into the
//! type's search domain: the sea, the sky, the land frontier or the own base
//! perimeter. The probe target follows the anchor → suspicion → frontier ranking
//! of [`crate::conjuncture::select_recon_probe`]; the frontier of the Infiltration
//! probe is the perimeter ring, never radar coverage (radar cannot see an
//! infiltrator). The branches are pure and consume no RNG.

use max_core::observer::ViewUnit;

use crate::conjuncture::{
    classify, select_recon_probe, ReconAnchor, ReconDomain, ReconKnowledge, SearchDomain,
    ThreatType,
};

use super::economy::{explore_destination, issue_explore_move, RECON_ENEMY_MARGIN};
use super::*;

/// Chebyshev radius of the own perimeter the infiltration guard walks.
pub(crate) const RECON_PERIMETER_RADIUS: i16 = 4;

/// The four per-type proactive reconnaissance branches, in declaration order.
pub(crate) fn conjuncture_recon_branches() -> Vec<BoxedNode<AiBlackboard>> {
    ThreatType::ALL
        .into_iter()
        .map(|threat_type| {
            guard_leaf(
                recon_branch_name(threat_type),
                move |blackboard| searcher_for(blackboard, threat_type).is_some(),
                recon_probe_leaf(threat_type),
            )
        })
        .collect()
}

/// The stable leaf name of one type's proactive probe branch.
const fn recon_branch_name(threat_type: ThreatType) -> &'static str {
    match threat_type {
        ThreatType::Naval => "ReconNaval",
        ThreatType::Air => "ReconAir",
        ThreatType::Ground => "ReconGround",
        ThreatType::Infiltration => "ReconInfiltration",
    }
}

/// One type's proactive probe action leaf.
fn recon_probe_leaf(threat_type: ThreatType) -> BoxedNode<AiBlackboard> {
    action_leaf("ConjunctureReconProbe", move |blackboard, outbox| {
        recon_probe(blackboard, outbox, threat_type)
    })
}

/// Whether the own infiltration guard can receive a perimeter patrol order.
pub(crate) fn infiltration_guard_available(blackboard: &AiBlackboard) -> bool {
    searcher_for(blackboard, ThreatType::Infiltration).is_some()
}

/// The perimeter patrol action leaf (`DefendInfiltration` and the Infiltration
/// reconnaissance probe share it).
pub(crate) fn perimeter_patrol_leaf() -> BoxedNode<AiBlackboard> {
    action_leaf("ConjuncturePerimeterPatrol", perimeter_patrol)
}

/// Orders the idle searcher of `threat_type` to its probe target.
fn recon_probe(
    blackboard: &mut AiBlackboard,
    outbox: &mut Outbox,
    threat_type: ThreatType,
) -> Status {
    let Some(unit) = searcher_for(blackboard, threat_type) else {
        return Status::Failure;
    };
    let knowledge = recon_knowledge(blackboard, threat_type);
    let probe = select_recon_probe(blackboard.threat_conjuncture(), threat_type, knowledge);
    let destination = match probe.domain {
        ReconDomain::Anchor { cell } | ReconDomain::Suspicion { cell } => Some(cell),
        ReconDomain::Frontier => match probe.search_domain() {
            SearchDomain::Perimeter => perimeter_destination(blackboard, &unit),
            SearchDomain::Sea | SearchDomain::Air | SearchDomain::Land => {
                explore_destination(blackboard, &unit)
            }
        },
    };

    let Some(destination) = destination else {
        return Status::Failure;
    };

    issue_explore_move(blackboard, outbox, &unit, destination)
}

/// Orders the own infiltration guard to the next perimeter ring cell.
fn perimeter_patrol(blackboard: &mut AiBlackboard, outbox: &mut Outbox) -> Status {
    let Some(unit) = searcher_for(blackboard, ThreatType::Infiltration) else {
        return Status::Failure;
    };

    let Some(destination) = perimeter_destination(blackboard, &unit) else {
        return Status::Failure;
    };

    issue_explore_move(blackboard, outbox, &unit, destination)
}

/// The lowest-id own unit that can still receive an order among the type's
/// searchers, primary searcher first (`THREAT_PROFILES` order).
fn searcher_for(blackboard: &AiBlackboard, threat_type: ThreatType) -> Option<ViewUnit> {
    let searchers = crate::conjuncture::THREAT_PROFILES[threat_type.index()].searchers;

    for searcher_type in searchers.iter().copied() {
        let unit = blackboard
            .own_units()
            .iter()
            .filter(|unit| unit.unit_type == searcher_type)
            .filter(|unit| unit.hits > 0 && unit.parent_unit.is_none())
            .filter(|unit| heuristics::can_be_ordered(unit))
            .min_by_key(|unit| unit.id);

        if let Some(unit) = unit {
            return Some(unit.clone());
        }
    }

    None
}

/// The anchor/suspicion knowledge of one type from the blackboard memory.
fn recon_knowledge(blackboard: &AiBlackboard, threat_type: ThreatType) -> ReconKnowledge {
    let mut anchor: Option<(i32, u16, Point)> = None;
    let mut latest: Option<(i32, u16, Point)> = None;

    for (id, seen) in blackboard.seen_enemies() {
        if classify(seen.unit_type) != Some(threat_type) {
            continue;
        }

        let weight = heuristics::unit_value(seen.unit_type).max(1);

        if anchor.is_none_or(|(best_weight, best_id, _)| {
            weight > best_weight || (weight == best_weight && *id < best_id)
        }) {
            anchor = Some((weight, *id, seen.cell));
        }

        if latest.is_none_or(|(best_turn, best_id, _)| {
            seen.turn > best_turn || (seen.turn == best_turn && *id < best_id)
        }) {
            latest = Some((seen.turn, *id, seen.cell));
        }
    }

    let suspicion = if blackboard.threat_conjuncture().suspicion[threat_type.index()] > 0 {
        latest.map(|(_, _, cell)| cell)
    } else {
        None
    };

    ReconKnowledge {
        anchor: anchor.map(|(weight, _, cell)| ReconAnchor { cell, weight }),
        suspicion,
    }
}

/// The next perimeter cell of the own base for a guard, deterministic and free of
/// enemy fire. The outer ring is preferred; the nearest unscouted cell wins, then
/// the nearest cell, then the ring's row-major order.
fn perimeter_destination(blackboard: &AiBlackboard, unit: &ViewUnit) -> Option<Point> {
    let view = blackboard.view()?;
    let hub = blackboard.hub();
    let threat = blackboard.threat_map();

    for radius in (1..=RECON_PERIMETER_RADIUS).rev() {
        let cells: Vec<Point> = heuristics::ring(hub, radius)
            .into_iter()
            .filter(|cell| cell != &unit.grid)
            .filter(|cell| heuristics::is_land(view, *cell))
            .filter(|cell| !heuristics::unit_on_cell(view, *cell))
            .filter(|cell| {
                threat.threat_at(*cell, RECON_ENEMY_MARGIN).is_none()
                    && threat.damage_at(*cell) == 0
            })
            .collect();

        let best = cells.into_iter().min_by_key(|cell| {
            (
                u8::from(blackboard.is_scouted(*cell)),
                blackboard::chebyshev(unit.grid, *cell),
                cell.x,
                cell.y,
            )
        });

        if best.is_some() {
            return best;
        }
    }

    None
}
