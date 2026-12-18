//! Utility selection over the driver's value function
//! (`playact-adoption.md` §1.2/§5, `ai-memory-architecture.md` §3).
//!
//! A tactical choice (`pick_engagement`, `finish_target`, `best_mine_site`,
//! `best_build_site`) ranks a candidate set that depends on the observation, so a fresh
//! `playact::UtilitySelector` is built for that choice. Each `UtilityChild` carries the
//! candidate's **value-function features** and its score closure reads the active
//! [`ValueWeights`] from the selector's world: the selector, not a scattered scan loop,
//! evaluates `V(c)` / `E_mine(c)` / `E_build(c)` / `P(t)`.
//!
//! The score domain of playact's utility children is the normalized `[0, 1]` interval
//! (the `UtilityCurve` input). The candidate scores are integer and may be negative, so
//! they are mapped to `[0, 1]` by a min-max shift before the identity `Linear` curve is
//! applied. The shift and every playact curve are strictly monotone, so the winner and
//! the tie order (the first maximum, i.e. the smallest tie key) are bit-identical to the
//! former raw-score scan. No float enters the value function itself: the comparison
//! order is fixed by the integer scores, the float domain is only the selector's
//! ranking carrier.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use playact::{
    Action, Blackboard, BoxedNode, Context, Node, Status, Time, UtilityChild, UtilityCurve,
    UtilitySelector,
};

use super::blackboard::{TargetFeatures, ValueFeatures, ValueWeights};

/// Which cell weighting of the value function a candidate's features take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CellPurpose {
    /// The mining-site value `E_mine(c)`.
    Mine,
    /// The building-site value `E_build(c)`.
    Build,
}

/// The value-function input of one utility candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UtilityScore {
    /// A cell with its raw features and the weighting that scores it.
    Cell {
        /// The raw integer features `F_i(c)`.
        features: ValueFeatures,
        /// The weighting applied to them.
        purpose: CellPurpose,
    },
    /// A target with the raw features of `P(t)`.
    Target(TargetFeatures),
}

impl UtilityScore {
    /// A cell candidate.
    pub(crate) const fn cell(features: ValueFeatures, purpose: CellPurpose) -> Self {
        Self::Cell { features, purpose }
    }

    /// A target candidate.
    pub(crate) const fn target(features: TargetFeatures) -> Self {
        Self::Target(features)
    }

    /// The integer value of the candidate under `weights`.
    pub(crate) const fn evaluate(self, weights: &ValueWeights) -> i32 {
        match self {
            Self::Cell { features, purpose } => match purpose {
                CellPurpose::Mine => weights.mine_value(&features),
                CellPurpose::Build => weights.build_value(&features),
            },
            Self::Target(features) => weights.action_value(&features).score,
        }
    }
}

/// One candidate with its value-function input: higher wins, ties keep insertion order.
pub(crate) struct Scored<T> {
    /// The value-function input of the candidate.
    pub(crate) utility: UtilityScore,
    /// The candidate itself.
    pub(crate) value: T,
}

/// Returns the candidate with the highest value after ordering the candidates by the
/// ascending tie key, so equal values resolve to the smallest tie key.
///
/// This is the utility-selector form of the hand-rolled scan: the score comparison is
/// playact's, the tie key is the caller's scan order (cell/id).
pub(crate) fn pick_with_ties<T, K: Ord>(
    weights: ValueWeights,
    mut candidates: Vec<(UtilityScore, K, T)>,
) -> Option<T> {
    candidates.sort_by(|left, right| left.1.cmp(&right.1));

    pick(
        weights,
        candidates
            .into_iter()
            .map(|(utility, _, value)| Scored { utility, value })
            .collect(),
    )
}

/// Returns the candidate with the highest value, selected by a playact
/// `UtilitySelector`.
///
/// Each utility child carries the candidate's value-function features; its score
/// closure evaluates the active [`ValueWeights`] from the selector's world and maps the
/// integer value to the `[0, 1]` domain of the identity `UtilityCurve::Linear`. The
/// selector evaluates every child and ticks only the winner.
pub(crate) fn pick<T>(weights: ValueWeights, candidates: Vec<Scored<T>>) -> Option<T> {
    if candidates.is_empty() {
        return None;
    }

    let raw: Vec<i32> = candidates
        .iter()
        .map(|candidate| candidate.utility.evaluate(&weights))
        .collect();
    let minimum = raw.iter().copied().min().unwrap_or(0);
    let maximum = raw.iter().copied().max().unwrap_or(0);

    let chosen = Arc::new(AtomicUsize::new(usize::MAX));
    let mut values = Vec::with_capacity(candidates.len());
    let mut children = Vec::with_capacity(candidates.len());

    for (index, candidate) in candidates.into_iter().enumerate() {
        values.push(candidate.value);

        let slot = Arc::clone(&chosen);
        let leaf: BoxedNode<ValueWeights> =
            Box::new(Action::new("UtilityChoice", move |_context| {
                slot.store(index, Ordering::Relaxed);

                Status::Success
            }));
        let utility = candidate.utility;

        children.push(
            UtilityChild::new(
                move |context: &Context<'_, ValueWeights>| {
                    let score = utility.evaluate(context.world_ref());

                    unit_interval(score, minimum, maximum)
                },
                leaf,
            )
            .with_curve(UtilityCurve::Linear),
        );
    }

    let mut selector = UtilitySelector::new(children);
    let mut board = Blackboard::new();
    let mut world = weights;
    let mut context = Context::new(&mut world, &mut board, Time::from_millis(0, 1));

    let _ = selector.tick(&mut context);

    let index = chosen.load(Ordering::Relaxed);

    if index >= values.len() {
        return None;
    }

    Some(values.swap_remove(index))
}

/// Maps an integer value into the `[0, 1]` domain of the utility curve by a min-max
/// shift. Equal values map to the same point, so ties are preserved; the shift is
/// strictly monotone, so the ranking is preserved (this is what keeps the behavior
/// bit-identical to the raw integer scan). A constant field maps to `1.0`.
pub(crate) fn unit_interval(score: i32, minimum: i32, maximum: i32) -> f32 {
    if maximum <= minimum {
        return 1.0;
    }

    let offset = i64::from(score) - i64::from(minimum);
    let span = i64::from(maximum) - i64::from(minimum);

    (offset as f32 / span as f32).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::{CellPurpose, Scored, UtilityScore};
    use crate::bt::blackboard::{TargetFeatures, ValueFeatures, ValueWeights};

    fn cell(threat: i32, resource: i32) -> ValueFeatures {
        ValueFeatures {
            threat,
            resource,
            proximity: 0,
            front: 0,
            connectivity: 0,
            flat: true,
        }
    }

    fn scored<T>(utility: UtilityScore, value: T) -> Scored<T> {
        Scored { utility, value }
    }

    #[test]
    fn the_highest_value_wins() {
        let weights = ValueWeights::DEFAULT;
        let candidates = vec![
            scored(UtilityScore::cell(cell(10, 1), CellPurpose::Mine), "low"),
            scored(UtilityScore::cell(cell(0, 9), CellPurpose::Mine), "high"),
            scored(UtilityScore::cell(cell(4, 5), CellPurpose::Mine), "middle"),
        ];

        assert_eq!(super::pick(weights, candidates), Some("high"));
    }

    #[test]
    fn a_tie_keeps_the_insertion_order() {
        let weights = ValueWeights::DEFAULT;
        let candidates = vec![
            scored(UtilityScore::cell(cell(2, 3), CellPurpose::Build), "first"),
            scored(UtilityScore::cell(cell(2, 3), CellPurpose::Build), "second"),
        ];

        assert_eq!(super::pick(weights, candidates), Some("first"));
    }

    #[test]
    fn negative_values_are_still_ranked() {
        let weights = ValueWeights::DEFAULT;
        let candidates = vec![
            scored(UtilityScore::cell(cell(40, 0), CellPurpose::Mine), "worse"),
            scored(UtilityScore::cell(cell(10, 0), CellPurpose::Mine), "better"),
        ];

        assert_eq!(super::pick(weights, candidates), Some("better"));
    }

    #[test]
    fn an_empty_candidate_set_selects_nothing() {
        assert_eq!(super::pick::<i32>(ValueWeights::DEFAULT, Vec::new()), None);
    }

    #[test]
    fn ties_resolve_by_the_smallest_tie_key() {
        let weights = ValueWeights::DEFAULT;
        let candidates = vec![
            (
                UtilityScore::cell(cell(2, 3), CellPurpose::Mine),
                (2, 5, 5),
                "cell 5",
            ),
            (
                UtilityScore::cell(cell(2, 3), CellPurpose::Mine),
                (2, 1, 1),
                "cell 1",
            ),
        ];

        assert_eq!(super::pick_with_ties(weights, candidates), Some("cell 1"));
    }

    #[test]
    fn a_target_candidate_reads_the_target_weights() {
        let weights = ValueWeights::DEFAULT;
        let candidates = vec![
            scored(
                UtilityScore::target(TargetFeatures {
                    priority: 0,
                    worth: 1,
                    distance_term: 20,
                    damage_term: 0,
                    distance: 1,
                }),
                "far",
            ),
            scored(
                UtilityScore::target(TargetFeatures {
                    priority: 32,
                    worth: 1,
                    distance_term: 1,
                    damage_term: 0,
                    distance: 2,
                }),
                "near",
            ),
        ];

        assert_eq!(super::pick(weights, candidates), Some("near"));
    }

    #[test]
    fn the_unit_interval_is_monotone_and_keeps_ties() {
        assert_eq!(super::unit_interval(-7, -7, 3), 0.0);
        assert_eq!(super::unit_interval(3, -7, 3), 1.0);
        assert!(super::unit_interval(0, -7, 3) > super::unit_interval(-1, -7, 3));
        assert_eq!(super::unit_interval(5, 5, 5), 1.0);
    }
}
