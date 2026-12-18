//! Unit tests of the goal layer's value types (phase 1: structures only).
//!
//! They pin the declaration orders, the integer accessors and the default state;
//! the selection and fold logic is not implemented yet by design.

use max_core::enums::VictoryType;
use max_core::geo::Point;
use max_core::observer::AiVisibleEventKind;

use super::*;
use crate::conjuncture::ThreatType;
use crate::strategy::Strategy;

/// The need declaration order is the tie-break order, and `index` is its slot.
#[test]
fn need_kinds_keep_the_declaration_order() {
    assert_eq!(
        NeedKind::ALL,
        [
            NeedKind::Economy,
            NeedKind::Attack,
            NeedKind::Defense,
            NeedKind::Scouting,
            NeedKind::Utilization,
            NeedKind::Integrity,
            NeedKind::Score,
        ]
    );
    assert_eq!(NeedKind::COUNT, NeedKind::ALL.len());

    for (index, kind) in NeedKind::ALL.into_iter().enumerate() {
        assert_eq!(kind.index(), index);
    }
}

/// The report names use the oracle vocabulary.
#[test]
fn need_kind_names_are_stable() {
    let names: Vec<&str> = NeedKind::ALL.into_iter().map(NeedKind::name).collect();

    assert_eq!(
        names,
        vec![
            "Economy",
            "Attack",
            "Defense",
            "Scouting",
            "Utilization",
            "Integrity",
            "Score",
        ]
    );
}

/// The weight accessors cover all seven need slots.
#[test]
fn need_weights_round_trip_through_the_accessors() {
    let mut weights = NeedWeights::default();

    assert_eq!(weights, NeedWeights::default());

    for (index, kind) in NeedKind::ALL.into_iter().enumerate() {
        weights.set(kind, index as i32 + 1);
    }

    for (index, kind) in NeedKind::ALL.into_iter().enumerate() {
        assert_eq!(weights.weight(kind), index as i32 + 1);
    }
}

/// The default weight block is the zeroed state (no goal has been selected yet).
#[test]
fn weight_state_defaults_to_zero() {
    let state = WeightState::default();

    assert_eq!(state.base, NeedWeights::default());
    assert_eq!(state.current, NeedWeights::default());
    assert_eq!(state.serial, 0);
    assert_eq!(state.last_audit_turn, 0);
}

/// The goal carries the victory type and its limit.
#[test]
fn goal_keeps_victory_and_limit() {
    let duration = Goal::from_parts(VictoryType::Duration, 50);
    let score = Goal::from_parts(VictoryType::Score, 100);

    assert_eq!(duration.victory, VictoryType::Duration);
    assert_eq!(duration.limit, 50);
    assert_eq!(score.victory, VictoryType::Score);
    assert_eq!(score.limit, 100);
}

/// The profile carries the goal, the base weights and one bias per strategy.
#[test]
fn goal_profile_keeps_the_base_weights_and_strategy_bias() {
    let base = NeedWeights {
        economy: 3,
        attack: 5,
        defense: 4,
        scouting: 2,
        utilization: 5,
        integrity: 3,
        score: 1,
    };
    let mut strategy_bias = [0; Strategy::COUNT];
    strategy_bias[Strategy::TankHorde.index()] = 4;
    let goal = Goal::from_parts(VictoryType::Duration, 50);
    let profile = GoalProfile {
        goal,
        base,
        strategy_bias,
    };

    assert_eq!(profile.goal, goal);
    assert_eq!(profile.base, base);
    assert_eq!(profile.strategy_bias.len(), Strategy::COUNT);
    assert_eq!(profile.strategy_bias[Strategy::TankHorde.index()], 4);
}

/// The task records carry the need, the weight, the score and the reason.
#[test]
fn need_and_threat_tasks_carry_their_anchors() {
    let cell = Point::new(12, 34);
    let reason = TaskReason::Threat {
        cell,
        threat_type: ThreatType::Ground,
    };
    let need = NeedTask {
        kind: NeedKind::Defense,
        weight: 8,
        score: 5,
        reason,
    };
    let threat = ThreatTask {
        kind: ThreatKind::EnemySpotted,
        weight: 3,
        score: 7,
        cell,
    };

    assert_eq!(need.kind, NeedKind::Defense);
    assert_eq!(need.weight, 8);
    assert_eq!(need.score, 5);
    assert_eq!(need.reason, reason);
    assert_eq!(threat.kind, ThreatKind::EnemySpotted);
    assert_eq!(threat.weight, 3);
    assert_eq!(threat.score, 7);
    assert_eq!(threat.cell, cell);
}

/// The event and audit reasons keep their payloads.
#[test]
fn task_reasons_keep_their_payloads() {
    assert_eq!(TaskReason::Goal, TaskReason::Goal);
    assert_eq!(TaskReason::Audit, TaskReason::Audit);
    assert_eq!(
        TaskReason::Event {
            kind: AiVisibleEventKind::EnemySpotted
        },
        TaskReason::Event {
            kind: AiVisibleEventKind::EnemySpotted
        }
    );
    assert_eq!(
        TaskReason::Threat {
            cell: Point::new(1, 2),
            threat_type: ThreatType::Naval,
        },
        TaskReason::Threat {
            cell: Point::new(1, 2),
            threat_type: ThreatType::Naval,
        }
    );
    assert_ne!(
        TaskReason::Threat {
            cell: Point::new(1, 2),
            threat_type: ThreatType::Naval,
        },
        TaskReason::Threat {
            cell: Point::new(1, 2),
            threat_type: ThreatType::Air,
        }
    );
}

/// The scores table has one slot per need; the decision records the choice anchors.
#[test]
fn need_scores_and_task_decision_have_one_slot_per_need() {
    let scores = NeedScores::default();

    assert_eq!(scores.scores, [0; NeedKind::COUNT]);

    let decision = TaskDecision {
        scores,
        task: NeedKind::Economy,
        reason: TaskReason::Goal,
        turn: 3,
        seq: 9,
        journal_seq: 4,
    };

    assert_eq!(decision.scores, scores);
    assert_eq!(decision.task, NeedKind::Economy);
    assert_eq!(decision.reason, TaskReason::Goal);
    assert_eq!(decision.turn, 3);
    assert_eq!(decision.seq, 9);
    assert_eq!(decision.journal_seq, 4);
}
