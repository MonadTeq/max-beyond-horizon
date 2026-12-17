//! Unit tests of the goal layer's event fold (phase 3).
//!
//! They pin the §4 need-delta table, the saturating clamp, the `Phase` decay toward
//! the base, the journal order and the equivalence gate `fold == rebuild`. The
//! resync repair is pinned against the aggregated `ViewHistory`, and none of these
//! functions touches the tick path.

use std::collections::VecDeque;

use max_core::enums::{ResearchTopic, UnitType};
use max_core::geo::Point;
use max_core::observer::{
    AiVisibleEvent, OrderRejectReason, ViewAttackHistory, ViewEnemyComposition, ViewHistory,
    ViewPhaseKind, ViewResourceHistory,
};
use max_core::production::ProductionEventKind;
use max_core::team::TeamId;
use max_core::unit::UnitId;
use max_core::{PacketKind, ResourceKind};

use super::*;
use crate::bt::AiBlackboard;
use crate::rng::DriverRng;

/// A mid-range base so negative deltas stay above the zero clamp.
fn base() -> NeedWeights {
    NeedWeights {
        economy: 10,
        attack: 10,
        defense: 10,
        scouting: 10,
        utilization: 10,
        integrity: 10,
        score: 10,
    }
}

/// An expected delta literal.
fn weights(
    economy: i32,
    attack: i32,
    defense: i32,
    scouting: i32,
    utilization: i32,
    integrity: i32,
    score: i32,
) -> NeedWeights {
    NeedWeights {
        economy,
        attack,
        defense,
        scouting,
        utilization,
        integrity,
        score,
    }
}

fn phase(turn: i32) -> AiVisibleEvent {
    AiVisibleEvent::Phase {
        seq: 1,
        phase: ViewPhaseKind::TurnStart,
        turn_counter: turn,
        active_turn_team: TeamId::RED,
    }
}

fn enemy_spotted() -> AiVisibleEvent {
    AiVisibleEvent::EnemySpotted {
        seq: 1,
        unit: UnitId(1),
        unit_type: UnitType::Tank,
        team: TeamId::GREEN,
        grid: Point::new(2, 3),
        hits: Some(10),
        order: None,
    }
}

fn enemy_lost() -> AiVisibleEvent {
    AiVisibleEvent::EnemyLost {
        seq: 1,
        unit: UnitId(1),
        unit_type: UnitType::Tank,
        grid: Point::new(2, 3),
    }
}

fn unit_attacked(unit_type: UnitType) -> AiVisibleEvent {
    AiVisibleEvent::UnitAttacked {
        seq: 1,
        unit: UnitId(1),
        unit_type,
        grid: Point::new(2, 3),
        hits: 5,
        damage: 2,
    }
}

fn unit_destroyed(unit_type: UnitType) -> AiVisibleEvent {
    AiVisibleEvent::UnitDestroyed {
        seq: 1,
        unit: UnitId(1),
        unit_type,
        grid: Point::new(2, 3),
    }
}

fn sabotage() -> AiVisibleEvent {
    AiVisibleEvent::Sabotage {
        seq: 1,
        unit: UnitId(1),
        unit_type: UnitType::Tank,
        captured: false,
        turns: 1,
    }
}

fn production(unit_type: UnitType) -> AiVisibleEvent {
    AiVisibleEvent::Production {
        seq: 1,
        spawned: UnitId(1),
        unit_type,
        builder: None,
        kind: ProductionEventKind::Spawned,
    }
}

fn research() -> AiVisibleEvent {
    AiVisibleEvent::Research {
        seq: 1,
        topic: ResearchTopic::Attack,
        level: 1,
    }
}

fn industry() -> AiVisibleEvent {
    AiVisibleEvent::Industry {
        seq: 1,
        complex: 0,
        message: "complex 0: power -5, workers 0".to_string(),
    }
}

fn minefield_spotted() -> AiVisibleEvent {
    AiVisibleEvent::MinefieldSpotted {
        seq: 1,
        grid: Point::new(4, 5),
        mine_type: UnitType::LandMine,
    }
}

fn attack_aggregate() -> AiVisibleEvent {
    AiVisibleEvent::AttackAggregate {
        seq: 1,
        enemy: UnitId(2),
        unit_type: UnitType::Tank,
        attacks: 1,
        window_ticks: 10,
        first_seq: 1,
        last_seq: 1,
    }
}

fn resource_open() -> AiVisibleEvent {
    AiVisibleEvent::ResourceOpenAggregate {
        seq: 1,
        grid: Point::new(4, 5),
        kind: ResourceKind::Raw,
        amount: 5,
        opened_seq: 1,
    }
}

fn enemy_composition() -> AiVisibleEvent {
    AiVisibleEvent::EnemyCompositionAggregate {
        seq: 1,
        unit_type: UnitType::Tank,
        team: TeamId::GREEN,
        seen: 1,
        last_seen_seq: 1,
    }
}

fn chat() -> AiVisibleEvent {
    AiVisibleEvent::Chat {
        seq: 1,
        team: TeamId::RED,
        text: "hello".to_string(),
    }
}

fn order_rejected() -> AiVisibleEvent {
    AiVisibleEvent::OrderRejected {
        seq: 1,
        kind: PacketKind::Chat,
        unit: None,
        reason: OrderRejectReason::ChatBudgetExceeded,
    }
}

/// Every event kind of the vocabulary, in a deterministic sequence.
fn sample_events() -> Vec<AiVisibleEvent> {
    vec![
        phase(1),
        enemy_spotted(),
        enemy_lost(),
        unit_attacked(UnitType::Tank),
        unit_attacked(UnitType::EcoSphere),
        unit_destroyed(UnitType::Tank),
        unit_destroyed(UnitType::Connector),
        sabotage(),
        production(UnitType::Tank),
        production(UnitType::EcoSphere),
        production(UnitType::Constructor),
        research(),
        industry(),
        minefield_spotted(),
        attack_aggregate(),
        resource_open(),
        enemy_composition(),
        chat(),
        order_rejected(),
    ]
}

/// A deterministic pseudo-random event sequence (a fixed LCG in the test only).
fn generated_sequence(len: usize) -> Vec<AiVisibleEvent> {
    let templates = sample_events();
    let mut seed = 0x1234_5678u32;
    let mut events = Vec::with_capacity(len);

    for _ in 0..len {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let index = usize::try_from(seed).unwrap_or(0) >> 16;
        events.push(templates[index % templates.len()].clone());
    }

    events
}

/// The constants are the §4 values.
#[test]
fn the_cap_and_decay_step_are_the_designed_values() {
    assert_eq!(WEIGHT_CAP, 32);
    assert_eq!(WEIGHT_DECAY_STEP, 1);
}

/// Every event kind maps to its documented need deltas.
#[test]
fn every_event_maps_to_the_documented_need_deltas() {
    assert_eq!(event_delta(&phase(1)), weights(0, 0, 0, 0, 0, 0, 0));
    assert_eq!(event_delta(&chat()), weights(0, 0, 0, 0, 0, 0, 0));
    assert_eq!(event_delta(&order_rejected()), weights(0, 0, 0, 0, 0, 0, 0));

    assert_eq!(event_delta(&enemy_spotted()), weights(0, 2, 2, -1, 0, 0, 0));
    assert_eq!(event_delta(&enemy_lost()), weights(0, -1, 0, 2, 0, 0, 0));

    assert_eq!(
        event_delta(&unit_attacked(UnitType::Tank)),
        weights(0, 1, 2, 0, 0, 0, 0)
    );
    assert_eq!(
        event_delta(&unit_attacked(UnitType::EcoSphere)),
        weights(0, 1, 2, 0, 0, 1, 0)
    );

    assert_eq!(
        event_delta(&unit_destroyed(UnitType::Tank)),
        weights(0, 2, 1, 0, 0, 0, 0)
    );
    assert_eq!(
        event_delta(&unit_destroyed(UnitType::Connector)),
        weights(0, 2, 1, 0, 0, 2, 0)
    );

    assert_eq!(
        event_delta(&attack_aggregate()),
        weights(0, 2, 1, 0, 0, 0, 0)
    );
    assert_eq!(
        event_delta(&production(UnitType::Tank)),
        weights(-1, 1, 0, 0, 0, 0, 0)
    );
    assert_eq!(
        event_delta(&production(UnitType::EcoSphere)),
        weights(-1, 0, 0, 0, 0, 0, 2)
    );
    assert_eq!(
        event_delta(&production(UnitType::Constructor)),
        weights(0, 0, 0, 0, 0, 0, 0)
    );

    assert_eq!(event_delta(&research()), weights(1, 0, 0, 0, 0, 0, 0));
    assert_eq!(event_delta(&sabotage()), weights(0, 0, 1, 0, 0, 2, 0));
    assert_eq!(event_delta(&industry()), weights(1, 0, 0, 0, 0, 2, 0));
    assert_eq!(
        event_delta(&minefield_spotted()),
        weights(0, 0, 2, 1, 0, 0, 0)
    );
    assert_eq!(event_delta(&resource_open()), weights(2, 0, 0, 0, 0, 0, 0));
    assert_eq!(
        event_delta(&enemy_composition()),
        weights(0, 1, 1, 0, 0, 0, 0)
    );
}

/// One event mutates only its need slots, from the base, and advances the serial.
#[test]
fn apply_event_advances_the_serial_and_keeps_the_other_weights() {
    let mut state = fold_events(base(), &[]);

    apply_event(&mut state, &enemy_spotted());

    assert_eq!(
        state.current,
        weights(10, 12, 12, 9, 10, 10, 10),
        "EnemySpotted: attack/defense +2, scouting -1"
    );
    assert_eq!(state.serial, 1);
    assert_eq!(state.last_audit_turn, 0);
}

/// Repeated raises saturate at the cap and repeated drops stop at zero.
#[test]
fn weights_saturate_at_the_cap_and_at_zero() {
    let events: Vec<AiVisibleEvent> = (0..100).map(|_| enemy_spotted()).collect();
    let mut state = fold_events(NeedWeights::default(), &events);

    assert_eq!(state.current.attack, WEIGHT_CAP);
    assert_eq!(state.current.defense, WEIGHT_CAP);
    assert_eq!(
        state.current.scouting, 0,
        "the negative delta never goes below zero"
    );
    assert_eq!(state.current.economy, 0);

    let decay: Vec<AiVisibleEvent> = (0..(WEIGHT_CAP + 8)).map(phase).collect();
    for event in &decay {
        apply_event(&mut state, event);
    }

    assert_eq!(state.current.attack, 0, "the bias decays back to the base");
    assert_eq!(state.current.defense, 0);
    assert_eq!(state.current.scouting, 0);

    let mut dropped = fold_events(NeedWeights::default(), &[enemy_lost()]);
    assert_eq!(dropped.current.attack, 0, "a negative delta stops at zero");
    assert_eq!(dropped.current.scouting, 2);

    apply_event(&mut dropped, &enemy_lost());
    apply_event(&mut dropped, &enemy_lost());
    assert_eq!(dropped.current.scouting, 6);

    for _ in 0..20 {
        apply_event(&mut dropped, &enemy_lost());
    }
    assert_eq!(
        dropped.current.scouting, WEIGHT_CAP,
        "the positive side saturates"
    );
}

/// A `Phase` boundary decays the bias one step toward the base and never crosses it.
#[test]
fn a_phase_ages_the_bias_toward_the_base() {
    let events = [enemy_spotted(), phase(2), phase(3)];
    let state = fold_events(base(), &events);

    assert_eq!(
        state.current,
        base(),
        "two turn boundaries cool the +2 attack/defense and the -1 scouting to the base"
    );
    assert_eq!(state.serial, 3);

    let after_one = fold_events(base(), &[enemy_spotted(), phase(2)]);
    assert_eq!(after_one.current.attack, 11);
    assert_eq!(after_one.current.defense, 11);
    assert_eq!(after_one.current.scouting, 10);
}

/// The fold clamps the base it starts from to the weight range, while keeping the
/// raw base as the anchor.
#[test]
fn the_base_is_clamped_into_current_and_preserved_as_the_anchor() {
    let raw = weights(100, -50, 0, 40, 10, 10, 10);
    let state = fold_events(raw, &[]);

    assert_eq!(state.base, raw);
    assert_eq!(state.current.economy, WEIGHT_CAP);
    assert_eq!(state.current.attack, 0);
    assert_eq!(state.current.scouting, WEIGHT_CAP);

    let decayed = fold_events(raw, &[phase(1)]);
    assert_eq!(
        decayed.current, state.current,
        "the clamped base is the decay target"
    );
}

/// The journal fold and the slice fold are the same function over the same order.
#[test]
fn fold_journal_matches_fold_events_and_reads_the_blackboard_journal() {
    let events = sample_events();
    let journal: VecDeque<AiVisibleEvent> = events.iter().cloned().collect();

    assert_eq!(fold_journal(base(), &journal), fold_events(base(), &events));

    let mut blackboard = AiBlackboard::new(TeamId::RED, DriverRng::from_seed(7), 32);
    for event in &events {
        blackboard.push_event(event.clone());
    }

    assert_eq!(
        fold_journal(base(), &journal),
        fold_journal(base(), blackboard.journal())
    );
    assert_eq!(blackboard.journal_serial(), events.len() as u64);
}

/// The equivalence gate: the incremental fold, the reference fold and the rebuild
/// agree on a randomized event sequence.
#[test]
fn fold_and_rebuild_agree_on_an_event_sequence() {
    let events = generated_sequence(256);

    let folded = fold_events(base(), &events);
    let rebuilt = rebuild_weights(base(), &events);
    let twice = fold_events(base(), &events);

    assert_eq!(folded, rebuilt);
    assert_eq!(folded, twice);
    assert_eq!(folded.serial, events.len() as u64);

    let mut incremental = fold_events(base(), &[]);
    for event in &events {
        apply_event(&mut incremental, event);
    }

    assert_eq!(incremental, folded);
}

/// A resync repairs the lost window from the aggregate history and re-stamps the
/// serial and the audit turn.
#[test]
fn resync_rebuilds_from_the_aggregated_history() {
    let history = ViewHistory {
        window_ticks: 10,
        attacks_on_visible_enemy: vec![ViewAttackHistory {
            enemy: UnitId(1),
            unit_type: UnitType::Tank,
            attacks: 2,
            first_seq: 10,
            last_seq: 11,
        }],
        resources_opened: vec![ViewResourceHistory {
            grid: Point::new(3, 4),
            kind: ResourceKind::Raw,
            amount: 5,
            opened_seq: 12,
        }],
        own_units_lost: 1,
        own_units_disabled: 1,
        enemy_composition: vec![ViewEnemyComposition {
            unit_type: UnitType::Tank,
            team: TeamId::GREEN,
            seen: 2,
            last_seen_seq: 13,
        }],
        last_seq: 14,
    };

    let state = rebuild_from_history(NeedWeights::default(), &history, &[], 77, 9);

    // AttackAggregate +2/+1, ResourceOpen +2 economy, EnemyComposition +1/+1,
    // UnitDestroyed +2/+1, Sabotage +2 integrity/+1 defense.
    assert_eq!(state.current, weights(2, 5, 4, 0, 0, 2, 0));
    assert_eq!(state.serial, 77);
    assert_eq!(state.last_audit_turn, 9);

    let mut reordered = history.clone();
    reordered.attacks_on_visible_enemy.reverse();
    reordered.resources_opened.reverse();
    reordered.enemy_composition.reverse();

    assert_eq!(
        rebuild_from_history(NeedWeights::default(), &reordered, &[], 77, 9),
        state,
        "the repair order is canonical, not the history vector order"
    );
}

/// A resync with an empty history resets the fold to the base and still updates the
/// serial and the audit anchors; a retained journal tail is folded afterwards.
#[test]
fn resync_resets_the_fold_and_folds_the_retained_tail() {
    let cleared = rebuild_from_history(base(), &ViewHistory::default(), &[], 42, 7);

    assert_eq!(cleared.current, base());
    assert_eq!(cleared.serial, 42);
    assert_eq!(cleared.last_audit_turn, 7);

    let tail = rebuild_from_history(
        NeedWeights::default(),
        &ViewHistory::default(),
        &[enemy_spotted(), phase(2)],
        5,
        3,
    );

    assert_eq!(tail.current, weights(0, 1, 1, 0, 0, 0, 0));
    assert_eq!(tail.serial, 5);
    assert_eq!(tail.last_audit_turn, 3);
}
