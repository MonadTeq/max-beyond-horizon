//! Utility selection for the tactical choices of the tree
//! (`playact-adoption.md` §1.2/§3).
//!
//! The candidate set of a tactical choice (`pick_engagement`, `finish_target`,
//! `best_mine_site`, `best_build_site`) is a function of the observation, so the
//! [`playact::UtilitySelector`] that ranks it is built for that choice: one
//! [`playact::UtilityChild`] per candidate, scored by the driver's own heuristic
//! function, with the scan order kept as the tie order. playact 0.5 keeps the children
//! of a `UtilitySelector` fixed at construction, so a fresh selector over the current
//! candidate set is the faithful way to rank a per-tick set. The scoring functions stay
//! in [`super::heuristics::scoring`]: this module performs only the max-score selection.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use playact::{
    Action, Blackboard, BoxedNode, Context, Node, Status, Time, UtilityChild, UtilitySelector,
};

/// One candidate with its heuristic score: higher wins, ties keep insertion order.
pub(crate) struct Scored<T> {
    /// The heuristic score of the candidate (the tree's `E_mine`/`E_build`/`P(t)` value).
    pub(crate) score: i32,
    /// The candidate itself.
    pub(crate) value: T,
}

/// Returns the candidate with the highest score after ordering the candidates by the
/// ascending tie key, so equal scores resolve to the smallest tie key.
///
/// This is the utility-selector form of the hand-rolled `sort_by_key` ranking: the
/// score comparison is playact's, the tie key is the caller's scan order.
pub(crate) fn pick_with_ties<T, K: Ord>(mut candidates: Vec<(i32, K, T)>) -> Option<T> {
    candidates.sort_by(|left, right| left.1.cmp(&right.1));

    pick(
        candidates
            .into_iter()
            .map(|(score, _, value)| Scored { score, value })
            .collect(),
    )
}

/// Returns the candidate with the highest score, selected by a playact `UtilitySelector`.
///
/// Each utility child carries the candidate's heuristic score and a thin leaf that
/// records the chosen index; the selector evaluates every child's score and ticks only
/// the winner. Integer scores are converted to the selector's `f32` utility domain,
/// which is exact for every score the tree produces (well below 2^24).
pub(crate) fn pick<T>(candidates: Vec<Scored<T>>) -> Option<T> {
    if candidates.is_empty() {
        return None;
    }

    let chosen = Arc::new(AtomicUsize::new(usize::MAX));
    let mut values = Vec::with_capacity(candidates.len());
    let mut children = Vec::with_capacity(candidates.len());

    for (index, candidate) in candidates.into_iter().enumerate() {
        values.push(candidate.value);

        let slot = Arc::clone(&chosen);
        let leaf: BoxedNode<()> = Box::new(Action::new("UtilityChoice", move |_context| {
            slot.store(index, Ordering::Relaxed);

            Status::Success
        }));
        let score = candidate.score;

        children.push(UtilityChild::new(move |_context| score as f32, leaf));
    }

    let mut selector = UtilitySelector::new(children);
    let mut board = Blackboard::new();
    let mut world = ();
    let mut context = Context::new(&mut world, &mut board, Time::from_millis(0, 1));

    let _ = selector.tick(&mut context);

    let index = chosen.load(Ordering::Relaxed);

    if index >= values.len() {
        return None;
    }

    Some(values.swap_remove(index))
}

#[cfg(test)]
mod tests {
    use super::{pick, Scored};

    #[test]
    fn the_highest_score_wins() {
        let candidates = vec![
            Scored {
                score: 4,
                value: "low",
            },
            Scored {
                score: 9,
                value: "high",
            },
            Scored {
                score: 7,
                value: "middle",
            },
        ];

        assert_eq!(pick(candidates), Some("high"));
    }

    #[test]
    fn a_tie_keeps_the_insertion_order() {
        let candidates = vec![
            Scored {
                score: 5,
                value: "first",
            },
            Scored {
                score: 5,
                value: "second",
            },
        ];

        assert_eq!(pick(candidates), Some("first"));
    }

    #[test]
    fn negative_scores_are_still_ranked() {
        let candidates = vec![
            Scored {
                score: -8,
                value: "worse",
            },
            Scored {
                score: -3,
                value: "better",
            },
        ];

        assert_eq!(pick(candidates), Some("better"));
    }

    #[test]
    fn an_empty_candidate_set_selects_nothing() {
        assert_eq!(pick::<i32>(Vec::new()), None);
    }
}
