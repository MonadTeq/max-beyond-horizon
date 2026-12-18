//! `max_drivers` — swappable order sources ("player drivers") for M.A.X. BRH.
//!
//! Design: `docs/architecture/ai-plugin-design.md` §4 (contract) and §7
//! (phase F1). The crate is the **injection layer** between a match and an order
//! source: the port's own AI (`builtin`) stays inside `max_core`, while a script,
//! a WASM plugin or an LLM agent is a [`PlayerDriver`] here.
//!
//! # The contract in one paragraph
//!
//! A driver sees one thing — [`max_core::observer::PlayerView`], the player-visible
//! projection of the slot (fog of war by default). It produces one thing — the same
//! [`max_core::input::Command`] the human's menus produce, built with the same
//! constructors (`max_core::order_build`), so there is no second order semantics.
//! The **host** ([`DriverHost`]) applies the ownership filter
//! ([`ownership::filter_orders`], gate G4), counts the turn budget, enforces the
//! timeout and walks the fallback ladder. Nothing else in the engine knows a driver
//! exists: the engine only distinguishes "this slot is led from outside"
//! (`SlotDriver::External`) and reports `TurnEvent::Driver`.
//!
//! # Determinism (N2, gates G1/G2)
//!
//! Only the driver's commands are input; the driver's own memory is outside the
//! simulation and never enters the snapshot/CRC. A driver may not touch the game
//! RNG (it does not get it), and a deterministic driver (the [`ScriptedDriver`]) run
//! twice from one seed produces bit-identical `snapshot_bytes`, `state_checksum` and
//! `replay_digest_crc`.
//!
//! # The event-driven path (phase F2, `ai-plugin-design.md` §4.6)
//!
//! [`event`] is the adapter that turns a decision engine into a `PlayerDriver`: it
//! spawns the engine on a thread, feeds it the per-slot event stream
//! ([`max_core::observer::AiVisibleEvent`], a projection of the observation, §4.6.2),
//! keeps the delivery non-blocking and the channel bounded, resyncs the blackboard with
//! the aggregated history after an overflow, and turns a panic or a wedged tick into
//! [`DriverStatus::Failed`] (the fallback ladder of §4.5). [`bt`] is the reference
//! engine: a small behavior tree whose `W` is the [`bt::AiBlackboard`] (snapshot +
//! journal + history + own threat map) and whose `C` is `Command` (§4.6.8). The
//! driver's dice come from its **own** generator, seeded by the host from the match seed
//! ([`rng::driver_seed`], §4.6.6) — never from the simulation's `GameState::rng`.
//!
//! # Fairness (N5, gate G5)
//!
//! The default observation is [`max_core::observer::Visibility::FogOfWar`]. A driver
//! that declares [`manifest::Fairness::Unfair`] is refused by [`DriverHost::install`]
//! unless the build carries `max_core`'s `dev-unfair-observer` feature — an unfair
//! driver cannot be installed into a release build at all.
//!
//! # Telemetry (Ar9)
//!
//! The `ai.evaluate_strategy` span of the telemetry catalog
//! (`docs/qa/telemetry-catalog.md` §4) belongs to the strategic layer
//! (`docs/ai/strategic-layer-design.md` §4/D7). This crate has no
//! `evaluate_strategy` function yet; the point is documented here and becomes a
//! `#[tracing::instrument(name = "ai.evaluate_strategy", level = "debug",
//! skip_all, fields(team, strategy, trigger))]` on that function when the layer
//! lands.
//!
//! # Example
//!
//! ```
//! use max_drivers::{DriverConfig, DriverHost, ScriptedDriver};
//! use max_core::observer::Visibility;
//! use max_core::team::TeamId;
//!
//! let mut host = DriverHost::new();
//! host.install(TeamId::GREEN, Box::new(ScriptedDriver::new()), DriverConfig::for_slot(TeamId::GREEN))
//!     .expect("the scripted demo driver is compatible");
//!
//! assert!(host.has_driver(TeamId::GREEN));
//! assert_eq!(Visibility::FogOfWar, max_core::observer::Visibility::default());
//! ```

#![forbid(unsafe_code)]

pub mod bt;
pub mod conjuncture;
pub mod driver;
pub mod event;
pub mod goal;
pub mod host;
pub mod manifest;
pub mod ownership;
pub mod rng;
pub mod scripted;
pub mod strategy;

pub use bt::{
    bt_manifest, fair_training_driver, fair_training_driver_for, fair_training_driver_with_mode,
    fair_training_manifest, reference_driver, reference_tree, training_driver, training_driver_for,
    training_manifest, training_tree, training_tree_for, AiBlackboard as BtBlackboard, BtDriver,
    EnemyCensusEntry, ReferenceDriver, StrategyProfile, SyncBtDriver, ThreatMap as DriverThreatMap,
    ValueField, ValueWeights, BT_DRIVER_ID, BT_DRIVER_VERSION, BT_MAX_OPERATIONS, COMMAND_OUTBOX,
    STRATEGY_LOG_CAPACITY,
};
pub use conjuncture::{
    alarm_signal, alarm_signal_with, apply_event as apply_conjuncture_event,
    apply_event_attributed, choose_recon_domain, classify, countermeasure_absent,
    countermeasure_absent_of, defense_weight, defense_weight_of, defense_weights,
    defense_weights_from_view, defense_weights_of, dominant,
    event_delta as conjuncture_event_delta, event_delta_attributed,
    fold_events as fold_conjuncture_events, fold_journal as fold_conjuncture_journal,
    infer_attacker, per_type_pressure, per_type_pressure_from_units, per_type_threat,
    per_type_threat_from_units, proactive_recon_probes, rebuild_conjuncture,
    rebuild_from_history as rebuild_conjuncture_from_history, recon_anchor_score, recon_probes,
    recon_suspicion_score, recon_weight, recon_weight_of, recon_weights, select_recon_probe,
    AlarmLevel, AlarmSignal, AlarmTrigger, ConjunctureSettings, DefenseCountermeasure, ReconAnchor,
    ReconDomain, ReconKnowledge, ReconProbe, SearchDomain, ThreatConjuncture, ThreatDelta,
    ThreatProfile, ThreatType, ALARM_COOLDOWN_TURNS, ALARM_FORCE, ALARM_MIN_TYPES, ALARM_TOTAL,
    ALARM_TURN_DELTA, ALARM_TYPE_WEIGHT, ATTACKED_WEIGHT, BLIND_HIT_WEIGHT,
    CONJUNCTURE_DEFENSE_BIAS, CONTACT_WEIGHT, COUNTER_ABSENT_GAIN, DEFENSE_CAP, DESTROYED_WEIGHT,
    MINE_WEIGHT, RECON_ANCHOR_GAIN, RECON_BASE, RECON_CAP, RECON_DOMAIN_GAIN, RECON_SUSPICION_GAIN,
    RECON_THREAT_GAIN, SABOTAGE_WEIGHT, SUSPICION_CAP, SUSPICION_DECAY_STEP, SUSPICION_GAIN,
    THREAT_CAP, THREAT_DECAY_STEP, THREAT_PROFILES, VISIBLE_WEIGHT,
};
pub use driver::{
    DriverConfig, DriverError, DriverId, DriverPhase, DriverReport, DriverSignal, DriverStatus,
    PlayerDriver, BUILTIN_DRIVER_ID, DRIVER_API_VERSION,
};
pub use event::{
    DriverChannelError, DriverInput, DriverLink, DriverObservation, DriverOutput, EventDriverHost,
    EventDriverSettings, EventDriverStats, ThreadMode,
};
pub use goal::{
    apply_event, audit_integrity, collect_need_tasks, collect_threat_tasks, decide_task,
    event_delta, fold_events, fold_journal, land_frontier_count, material_audit, material_pressure,
    need_scores, need_urgencies, rebuild_from_history, rebuild_weights, roll_task, score_tasks,
    scouting_urgency, select_kind, select_task, AuditPhase, Goal, GoalProfile, IntegrityFindings,
    MaterialAudit, NeedKind, NeedScores, NeedTask, NeedWeights, TaskDecision, TaskReason,
    ThreatKind, ThreatTask, WeightState, INTEGRITY_AUDIT_CADENCE, INTEGRITY_AUDIT_PHASES,
    MATERIAL_RESERVE_PERCENT, WEIGHT_CAP, WEIGHT_DECAY_STEP,
};
pub use host::{DriverHost, DriverPoll, DriverSlotState, DriverStats, DriverTurnOutcome};
pub use manifest::{DriverCaps, DriverKind, DriverManifest, Fairness};
pub use ownership::{
    filter_orders, sanitize_chat, DriverFilterReport, OrderLimits, RejectReason, RejectedCommand,
    MAX_CHAT_CHARS,
};
pub use rng::{driver_seed, DriverRng};
pub use scripted::{ScriptedDriver, SCRIPTED_DRIVER_ID};
pub use strategy::{
    Directive, ScoringEngine, Strategy, StrategyDecision, StrategyEngine, StrategyScores,
    StrategySettings, StrategyTrigger,
};
