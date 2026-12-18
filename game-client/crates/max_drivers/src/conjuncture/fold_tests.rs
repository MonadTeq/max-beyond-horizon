//! Unit tests of the conjuncture event fold (phase 4).
//!
//! They pin the §6 delta table, the census refresh, the saturating caps, the
//! `Phase` decay and the `turn_delta` restart, the attributed attacker path, the
//! `fold == rebuild` equivalence, the resync repair against the aggregated
//! `ViewHistory`, and the nearest-visible-anchor inference. None of these
//! functions runs on the driver tick path.

use std::collections::VecDeque;

use max_core::enums::{ResearchTopic, UnitType};
use max_core::geo::Point;
use max_core::observer::{
    AiVisibleEvent, OrderRejectReason, ViewAttackHistory, ViewEnemyComposition, ViewEnemyUnit,
    ViewHistory, ViewPhaseKind, ViewResourceHistory,
};
use max_core::production::ProductionEventKind;
use max_core::team::TeamId;
use max_core::unit::UnitId;
use max_core::{PacketKind, ResourceKind};

use super::*;
use crate::bt::AiBlackboard;
use crate::rng::DriverRng;

/// The expected per-type array in declaration order: Naval, Air, Ground,
/// Infiltration.
fn weights(naval: i32, air: i32, ground: i32, infiltration: i32) -> [i32; ThreatType::COUNT] {
    [naval, air, ground, infiltration]
}

fn phase(turn: i32) -> AiVisibleEvent {
    AiVisibleEvent::Phase {
        seq: 1,
        phase: ViewPhaseKind::TurnStart,
        turn_counter: turn,
        active_turn_team: TeamId::RED,
    }
}

fn enemy_spotted(unit_type: UnitType) -> AiVisibleEvent {
    AiVisibleEvent::EnemySpotted {
        seq: 1,
        unit: UnitId(1),
        unit_type,
        team: TeamId::GREEN,
        grid: Point::new(2, 3),
        hits: Some(10),
        order: None,
    }
}

fn enemy_lost(unit_type: UnitType) -> AiVisibleEvent {
    AiVisibleEvent::EnemyLost {
        seq: 1,
        unit: UnitId(1),
        unit_type,
        grid: Point::new(2, 3),
    }
}

fn unit_attacked() -> AiVisibleEvent {
    AiVisibleEvent::UnitAttacked {
        seq: 1,
        unit: UnitId(1),
        unit_type: UnitType::Tank,
        grid: Point::new(2, 3),
        hits: 5,
        damage: 2,
    }
}

fn unit_destroyed() -> AiVisibleEvent {
    AiVisibleEvent::UnitDestroyed {
        seq: 1,
        unit: UnitId(1),
        unit_type: UnitType::Tank,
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

fn attack_aggregate(unit_type: UnitType) -> AiVisibleEvent {
    AiVisibleEvent::AttackAggregate {
        seq: 1,
        enemy: UnitId(2),
        unit_type,
        attacks: 1,
        window_ticks: 10,
        first_seq: 1,
        last_seq: 1,
    }
}

fn enemy_composition(unit_type: UnitType, seen: u16) -> AiVisibleEvent {
    AiVisibleEvent::EnemyCompositionAggregate {
        seq: 1,
        unit_type,
        team: TeamId::GREEN,
        seen,
        last_seen_seq: 1,
    }
}

fn minefield_spotted(mine_type: UnitType) -> AiVisibleEvent {
    AiVisibleEvent::MinefieldSpotted {
        seq: 1,
        grid: Point::new(4, 5),
        mine_type,
    }
}

fn production() -> AiVisibleEvent {
    AiVisibleEvent::Production {
        seq: 1,
        spawned: UnitId(1),
        unit_type: UnitType::Tank,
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

fn resource_open() -> AiVisibleEvent {
    AiVisibleEvent::ResourceOpenAggregate {
        seq: 1,
        grid: Point::new(4, 5),
        kind: ResourceKind::Raw,
        amount: 5,
        opened_seq: 1,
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
        enemy_spotted(UnitType::Tank),
        enemy_spotted(UnitType::ArmouredPersonnelCarrier),
        enemy_spotted(UnitType::Awac),
        enemy_spotted(UnitType::Radar),
        enemy_lost(UnitType::Tank),
        unit_attacked(),
        unit_destroyed(),
        sabotage(),
        production(),
        research(),
        industry(),
        minefield_spotted(UnitType::LandMine),
        attack_aggregate(UnitType::Tank),
        resource_open(),
        enemy_composition(UnitType::Tank, 3),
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

fn enemy(unit_type: UnitType, cell: Point) -> ViewEnemyUnit {
    ViewEnemyUnit {
        id: 1,
        unit_type,
        team: TeamId::GREEN,
        grid: cell,
        spotted: true,
        hits: Some(10),
        orders: None,
    }
}

// ---------------------------------------------------------------------------
// The §6 constants and the delta table
// ---------------------------------------------------------------------------

/// The tunables are the §6 values.
#[test]
fn the_fold_tunables_are_the_documented_values() {
    assert_eq!(VISIBLE_WEIGHT, 2);
    assert_eq!(ATTACKED_WEIGHT, 2);
    assert_eq!(DESTROYED_WEIGHT, 3);
    assert_eq!(SABOTAGE_WEIGHT, 4);
    assert_eq!(MINE_WEIGHT, 1);
    assert_eq!(BLIND_HIT_WEIGHT, 1);
    assert_eq!(CONTACT_WEIGHT, 1);
    assert_eq!(SUSPICION_GAIN, 1);
    assert_eq!(THREAT_CAP, 32);
    assert_eq!(SUSPICION_CAP, 16);
    assert_eq!(THREAT_DECAY_STEP, 1);
    assert_eq!(SUSPICION_DECAY_STEP, 1);
}

/// Every threat-bearing event maps to its documented threat and suspicion delta.
#[test]
fn every_threat_event_maps_to_the_documented_delta() {
    let spotted = event_delta(&enemy_spotted(UnitType::Tank));

    assert_eq!(spotted.threat, weights(0, 0, 2, 0));
    assert_eq!(spotted.suspicion, weights(0, 0, 1, 0));

    let apc = event_delta(&enemy_spotted(UnitType::ArmouredPersonnelCarrier));

    assert_eq!(apc.threat, weights(0, 0, 2, 0));
    assert_eq!(
        apc.suspicion,
        weights(0, 0, 1, 1),
        "the APC is a commando carrier: it raises the infiltration suspicion"
    );

    let lost = event_delta(&enemy_lost(UnitType::Tank));

    assert_eq!(lost.threat, weights(0, 0, -2, 0));
    assert_eq!(lost.suspicion, weights(0, 0, 0, 0));

    let attacked = event_delta(&unit_attacked());

    assert_eq!(
        attacked.threat,
        weights(0, 0, 0, BLIND_HIT_WEIGHT),
        "an attack with no visible attacker is the blind hit"
    );
    assert_eq!(attacked.suspicion, weights(0, 0, 0, 0));

    let destroyed = event_delta(&unit_destroyed());

    assert_eq!(destroyed.threat, weights(0, 0, 0, BLIND_HIT_WEIGHT));

    let sabotage = event_delta(&sabotage());

    assert_eq!(sabotage.threat, weights(0, 0, 0, 4));
    assert_eq!(sabotage.suspicion, weights(0, 0, 0, 1));

    let contact = event_delta(&attack_aggregate(UnitType::Tank));

    assert_eq!(contact.threat, weights(0, 0, 1, 0));
    assert_eq!(contact.suspicion, weights(0, 0, 0, 0));

    let land = event_delta(&minefield_spotted(UnitType::LandMine));

    assert_eq!(land.threat, weights(0, 0, 1, 0));
    assert_eq!(land.suspicion, weights(0, 0, 1, 0));

    let sea = event_delta(&minefield_spotted(UnitType::SeaMine));

    assert_eq!(sea.threat, weights(1, 0, 0, 0));
    assert_eq!(sea.suspicion, weights(1, 0, 0, 0));
}

/// A non-threat, a phase boundary, the census refresh and the host facts carry no
/// additive delta.
#[test]
fn non_threat_events_carry_no_additive_delta() {
    for event in [
        phase(1),
        enemy_spotted(UnitType::Radar),
        enemy_spotted(UnitType::PowerStation),
        enemy_lost(UnitType::Radar),
        attack_aggregate(UnitType::Radar),
        enemy_composition(UnitType::Tank, 3),
        production(),
        research(),
        industry(),
        resource_open(),
        chat(),
        order_rejected(),
    ] {
        assert!(
            event_delta(&event).is_zero(),
            "the event must not contribute an additive delta: {event:?}"
        );
    }
}

/// The attributed form resolves an own attack or loss to the inferred attacker
/// type; the other events ignore the argument.
#[test]
fn the_attributed_delta_uses_the_inferred_attacker() {
    let attacked_air = event_delta_attributed(&unit_attacked(), Some(ThreatType::Air));

    assert_eq!(attacked_air.threat, weights(0, 2, 0, 0));
    assert_eq!(attacked_air.suspicion, weights(0, 0, 0, 0));

    let destroyed_naval = event_delta_attributed(&unit_destroyed(), Some(ThreatType::Naval));

    assert_eq!(destroyed_naval.threat, weights(3, 0, 0, 0));

    let attributed_spot =
        event_delta_attributed(&enemy_spotted(UnitType::Tank), Some(ThreatType::Air));

    assert_eq!(attributed_spot, event_delta(&enemy_spotted(UnitType::Tank)));

    let attributed_blind = event_delta_attributed(&unit_attacked(), None);

    assert_eq!(attributed_blind, event_delta(&unit_attacked()));
}

// ---------------------------------------------------------------------------
// Accumulation, caps, decay and the turn window
// ---------------------------------------------------------------------------

/// The fold accumulates the per-type threat and suspicion from the journal and
/// advances the serial.
#[test]
fn the_fold_accumulates_threat_and_suspicion() {
    let events = [
        enemy_spotted(UnitType::Tank),
        enemy_spotted(UnitType::Fighter),
        unit_attacked(),
        enemy_composition(UnitType::Tank, 5),
        sabotage(),
        minefield_spotted(UnitType::SeaMine),
    ];
    let state = fold_events(ThreatConjuncture::default(), &events);

    assert_eq!(state.threat, weights(1, 2, 2, 5));
    assert_eq!(state.suspicion, weights(1, 1, 5, 1));
    assert_eq!(state.turn_delta, weights(1, 2, 2, 5));
    assert_eq!(state.serial, 6);
    assert_eq!(state.last_decay_turn, 0);
    assert!(state.alarm.is_none());
}

/// A repeated raise saturates at the threat cap and the suspicion cap; a repeated
/// drop stops at zero.
#[test]
fn the_weights_saturate_at_the_caps_and_at_zero() {
    let spotted: Vec<AiVisibleEvent> = (0..100).map(|_| enemy_spotted(UnitType::Tank)).collect();
    let mut state = fold_events(ThreatConjuncture::default(), &spotted);

    assert_eq!(state.threat, weights(0, 0, THREAT_CAP, 0));
    assert_eq!(state.suspicion, weights(0, 0, SUSPICION_CAP, 0));
    assert_eq!(state.turn_delta, weights(0, 0, THREAT_CAP, 0));

    let decay: Vec<AiVisibleEvent> = (0..(THREAT_CAP + 8)).map(phase).collect();

    for event in &decay {
        apply_event(&mut state, event);
    }

    assert_eq!(state.threat, weights(0, 0, 0, 0));
    assert_eq!(state.suspicion, weights(0, 0, 0, 0));

    let mut dropped = fold_events(ThreatConjuncture::default(), &[enemy_lost(UnitType::Tank)]);

    assert_eq!(dropped.threat, weights(0, 0, 0, 0));
    assert_eq!(dropped.suspicion, weights(0, 0, 0, 0));

    for _ in 0..(THREAT_CAP + 8) {
        apply_event(&mut dropped, &enemy_lost(UnitType::Tank));
    }

    assert_eq!(
        dropped.threat,
        weights(0, 0, 0, 0),
        "the negative delta never goes below zero"
    );

    let capped = fold_events(
        ThreatConjuncture::default(),
        &[enemy_composition(UnitType::Tank, 1000)],
    );

    assert_eq!(capped.suspicion, weights(0, 0, SUSPICION_CAP, 0));
}

/// The census refresh raises the suspicion of its class and never lowers it.
#[test]
fn the_census_refresh_raises_suspicion_and_never_lowers_it() {
    let state = fold_events(
        ThreatConjuncture::default(),
        &[
            enemy_composition(UnitType::Tank, 5),
            enemy_composition(UnitType::Tank, 2),
            enemy_composition(UnitType::AssaultGun, 3),
        ],
    );

    assert_eq!(
        state.suspicion,
        weights(0, 0, 5, 0),
        "the cumulative census is a maximum, not a toggle"
    );

    let ignored = fold_events(
        ThreatConjuncture::default(),
        &[enemy_composition(UnitType::Radar, 7)],
    );

    assert_eq!(ignored.suspicion, weights(0, 0, 0, 0));
}

/// A `Phase` boundary decays both arrays one step toward zero and resets the
/// per-turn window.
#[test]
fn a_phase_decays_every_type_and_resets_the_turn_window() {
    let events = [
        enemy_spotted(UnitType::Tank),
        enemy_spotted(UnitType::Fighter),
        sabotage(),
        phase(4),
    ];
    let state = fold_events(ThreatConjuncture::default(), &events);

    assert_eq!(state.threat, weights(0, 1, 1, 3));
    assert_eq!(state.suspicion, weights(0, 0, 0, 0));
    assert_eq!(state.turn_delta, weights(0, 0, 0, 0));
    assert_eq!(state.last_decay_turn, 4);
    assert_eq!(state.serial, 4);

    let next = fold_events(state, &[phase(5)]);

    assert_eq!(next.threat, weights(0, 0, 0, 2));
    assert_eq!(next.last_decay_turn, 5);
}

/// The per-turn window accumulates the nominal threat deltas and a `Phase` clears
/// it, so a net-of-losses window is the alarm input of the later phase.
#[test]
fn the_turn_window_accumulates_and_resets() {
    let raised = fold_events(
        ThreatConjuncture::default(),
        &[enemy_spotted(UnitType::Tank), enemy_spotted(UnitType::Tank)],
    );

    assert_eq!(raised.turn_delta, weights(0, 0, 4, 0));

    let net = fold_events(
        ThreatConjuncture::default(),
        &[
            enemy_spotted(UnitType::Tank),
            enemy_spotted(UnitType::Tank),
            enemy_lost(UnitType::Tank),
        ],
    );

    assert_eq!(net.turn_delta, weights(0, 0, 2, 0));

    let reset = fold_events(
        ThreatConjuncture::default(),
        &[
            enemy_spotted(UnitType::Tank),
            enemy_spotted(UnitType::Tank),
            enemy_lost(UnitType::Tank),
            phase(3),
        ],
    );

    assert_eq!(reset.turn_delta, weights(0, 0, 0, 0));
    assert_eq!(reset.last_decay_turn, 3);
}

/// Ignored events still advance the serial, exactly like the goal fold.
#[test]
fn ignored_events_still_advance_the_serial() {
    let events = [
        production(),
        research(),
        industry(),
        resource_open(),
        chat(),
        order_rejected(),
        enemy_composition(UnitType::Radar, 3),
    ];
    let state = fold_events(ThreatConjuncture::default(), &events);

    assert_eq!(
        state,
        ThreatConjuncture {
            serial: events.len() as u64,
            ..ThreatConjuncture::default()
        }
    );
}

/// The attributed step routes an own attack or loss to the inferred attacker and
/// a blind hit to Infiltration; the victim type is not the attacker.
#[test]
fn apply_event_attributed_routes_the_attack_to_the_attacker() {
    let mut state = ThreatConjuncture::default();

    apply_event_attributed(&mut state, &unit_attacked(), Some(ThreatType::Air));

    assert_eq!(state.threat, weights(0, 2, 0, 0));
    assert_eq!(state.serial, 1);

    apply_event_attributed(&mut state, &unit_destroyed(), Some(ThreatType::Naval));

    assert_eq!(state.threat, weights(3, 2, 0, 0));

    let mut blind = ThreatConjuncture::default();

    apply_event(&mut blind, &unit_attacked());

    assert_eq!(blind.threat, weights(0, 0, 0, 1));
}

// ---------------------------------------------------------------------------
// The equivalence gate and the journal
// ---------------------------------------------------------------------------

/// The journal fold and the slice fold are the same function over the same order.
#[test]
fn fold_journal_matches_fold_events_and_reads_the_blackboard_journal() {
    let events = sample_events();
    let journal: VecDeque<AiVisibleEvent> = events.iter().cloned().collect();

    assert_eq!(
        fold_journal(ThreatConjuncture::default(), &journal),
        fold_events(ThreatConjuncture::default(), &events)
    );

    let mut blackboard = AiBlackboard::new(TeamId::RED, DriverRng::from_seed(7), 32);

    for event in &events {
        blackboard.push_event(event.clone());
    }

    assert_eq!(
        fold_journal(ThreatConjuncture::default(), &journal),
        fold_journal(ThreatConjuncture::default(), blackboard.journal())
    );
    assert_eq!(blackboard.journal_serial(), events.len() as u64);
}

/// The equivalence gate: the incremental fold, the reference fold and the rebuild
/// agree on a randomized event sequence.
#[test]
fn fold_and_rebuild_agree_on_an_event_sequence() {
    let events = generated_sequence(256);
    let base = ThreatConjuncture::default();

    let folded = fold_events(base, &events);
    let rebuilt = rebuild_conjuncture(base, &events);
    let twice = fold_events(base, &events);

    assert_eq!(folded, rebuilt);
    assert_eq!(folded, twice);
    assert_eq!(folded.serial, events.len() as u64);

    for threat_type in ThreatType::ALL {
        let index = threat_type.index();

        assert!((0..=THREAT_CAP).contains(&folded.threat[index]));
        assert!((0..=SUSPICION_CAP).contains(&folded.suspicion[index]));
        assert!((0..=THREAT_CAP).contains(&folded.turn_delta[index]));
    }

    let mut incremental = base;

    for event in &events {
        apply_event(&mut incremental, event);
    }

    assert_eq!(incremental, folded);
}

// ---------------------------------------------------------------------------
// The resync repair
// ---------------------------------------------------------------------------

/// A resync repairs the lost window from the history aggregates and the own-loss
/// counters, restarts the turn window and stamps the anchors.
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
        enemy_composition: vec![
            ViewEnemyComposition {
                unit_type: UnitType::Awac,
                team: TeamId::GREEN,
                seen: 2,
                last_seen_seq: 13,
            },
            ViewEnemyComposition {
                unit_type: UnitType::Tank,
                team: TeamId::GREEN,
                seen: 3,
                last_seen_seq: 12,
            },
        ],
        last_seq: 14,
    };

    let state = rebuild_from_history(ThreatConjuncture::default(), &history, &[], 77, 9);

    // AttackAggregate Tank: ground +1; composition Awac/Tank: air suspicion 2,
    // ground suspicion 3; own loss: blind hit +1 infiltration; own disable:
    // sabotage +4 infiltration and +1 infiltration suspicion.
    assert_eq!(state.threat, weights(0, 0, 1, 5));
    assert_eq!(state.suspicion, weights(0, 2, 3, 1));
    assert_eq!(state.turn_delta, weights(0, 0, 0, 0));
    assert_eq!(state.serial, 77);
    assert_eq!(state.last_decay_turn, 9);

    let mut reordered = history.clone();

    reordered.attacks_on_visible_enemy.reverse();
    reordered.resources_opened.reverse();
    reordered.enemy_composition.reverse();

    assert_eq!(
        rebuild_from_history(ThreatConjuncture::default(), &reordered, &[], 77, 9),
        state,
        "the repair order is canonical, not the history vector order"
    );
}

/// A resync with an empty history clears the posture and still stamps the serial
/// and the decay anchor; a retained journal tail is folded afterwards.
#[test]
fn resync_clears_the_posture_and_folds_the_retained_tail() {
    let cleared = rebuild_from_history(
        ThreatConjuncture::default(),
        &ViewHistory::default(),
        &[],
        42,
        7,
    );

    assert_eq!(
        cleared,
        ThreatConjuncture {
            serial: 42,
            last_decay_turn: 7,
            ..ThreatConjuncture::default()
        }
    );

    let tail = rebuild_from_history(
        ThreatConjuncture::default(),
        &ViewHistory::default(),
        &[enemy_spotted(UnitType::Tank), phase(2)],
        5,
        3,
    );

    assert_eq!(tail.threat, weights(0, 0, 1, 0));
    assert_eq!(tail.suspicion, weights(0, 0, 0, 0));
    assert_eq!(tail.turn_delta, weights(0, 0, 0, 0));
    assert_eq!(tail.serial, 5);
    assert_eq!(tail.last_decay_turn, 3);
}

// ---------------------------------------------------------------------------
// The attacker inference
// ---------------------------------------------------------------------------

/// The nearest eligible visible anchor supplies the attacker type.
#[test]
fn infer_attacker_picks_the_nearest_eligible_anchor() {
    let victim = Point::new(10, 10);
    let anchors = [
        enemy(UnitType::Tank, Point::new(10, 12)),
        enemy(UnitType::Bomber, Point::new(10, 9)),
    ];

    assert_eq!(
        infer_attacker(victim, UnitType::Tank, &anchors),
        Some(ThreatType::Air),
        "the bomber is the nearest anchor that can reach and attack the tank"
    );

    let reversed: Vec<ViewEnemyUnit> = anchors.iter().rev().cloned().collect();

    assert_eq!(
        infer_attacker(victim, UnitType::Tank, &reversed),
        Some(ThreatType::Air),
        "the scan order does not change the result"
    );
}

/// An anchor that cannot legally attack the victim is not an attacker candidate,
/// however close it is.
#[test]
fn infer_attacker_skips_an_ineligible_anchor() {
    let victim = Point::new(10, 10);
    let anchors = [
        enemy(UnitType::Fighter, Point::new(10, 9)),
        enemy(UnitType::Tank, Point::new(10, 13)),
    ];

    assert_eq!(
        infer_attacker(victim, UnitType::Tank, &anchors),
        Some(ThreatType::Ground),
        "the fighter cannot attack ground, so the farther tank is the attacker"
    );

    let only_fighter = [enemy(UnitType::Fighter, Point::new(10, 9))];

    assert_eq!(
        infer_attacker(victim, UnitType::Tank, &only_fighter),
        None,
        "no eligible anchor is the blind hit"
    );
}

/// A tie on the distance keeps the lower cell coordinates, the
/// `nearest_enemy` discipline.
#[test]
fn infer_attacker_breaks_a_tie_by_cell_coordinates() {
    let victim = Point::new(10, 10);
    let anchors = [
        enemy(UnitType::Tank, Point::new(11, 10)),
        enemy(UnitType::Bomber, Point::new(9, 10)),
    ];

    assert_eq!(
        infer_attacker(victim, UnitType::Tank, &anchors),
        Some(ThreatType::Air),
        "the bomber cell (9, 10) sorts before the tank cell (11, 10)"
    );
}
