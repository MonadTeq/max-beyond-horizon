//! The **conjuncture layer** of the driver AI
//! (`docs/ai/defense-conjuncture-strategy.md` §2–§5).
//!
//! The layer between the goal layer and the strategic layer: the momentary threat
//! posture decomposed into four [`ThreatType`]s (Naval, Air, Ground, Infiltration),
//! each with a proactive reconnaissance task and a per-type defense
//! countermeasure. It owns no simulation access and no new command vocabulary; it
//! only re-weights existing tasks and biases the existing posture scorer.
//!
//! Phase 1 ships the **structures and the static per-type tables**: the threat
//! types, the event-folded state (`ThreatConjuncture`), the recon and defense
//! records, the alarm signal, the per-type [`ThreatProfile`] table, the pure
//! [`classify`] mapping and [`ConjunctureSettings`]. Phase 2 adds the **proactive
//! reconnaissance** (§4): the per-type probe weight and the anchor → suspicion →
//! frontier target selection over the profile's searchers and search surface.
//! Phase 3 adds the **per-type defense weights** (§5): the threat anchors, the
//! ring pressure, the counter-absence term and the integer weight sum. Phase 4
//! adds the **event fold** (§6, §9): the per-type threat and suspicion accumulate
//! from the `AiVisibleEvent` journal, the `Phase` boundary decays them and resets
//! the per-turn window, and the resync repair rebuilds from the aggregated
//! history. Phase 5 adds the **goal integration** (§8.1): the goal arbiter's
//! `Defense` urgency sums the four per-type defense weights and the task reason
//! records the dominant type. Phase 6 adds the **alarm** (§7) and wires the
//! event fold and the alarm into the driver tick: a sharp jump in the folded threat
//! arms the strategic evaluation inside the switch cooldown, or forces `Defensive`
//! at the level-2 total.
//!
//! All weights are integers, the ties are resolved by the declaration order of
//! [`ThreatType`], and the layer consumes no RNG (§9).

mod alarm;
mod classify;
mod defense;
mod fold;
mod profile;
mod recon;
mod settings;
mod types;

pub use alarm::{alarm_signal, alarm_signal_with};
pub use classify::classify;
pub use defense::{
    countermeasure_absent, countermeasure_absent_of, defense_weight, defense_weight_of,
    defense_weights, defense_weights_from_view, defense_weights_of, dominant, per_type_pressure,
    per_type_pressure_from_units, per_type_threat, per_type_threat_from_units, COUNTER_ABSENT_GAIN,
    DEFENSE_CAP,
};
pub use fold::{
    apply_event, apply_event_attributed, event_delta, event_delta_attributed, fold_events,
    fold_journal, infer_attacker, rebuild_conjuncture, rebuild_from_history, ThreatDelta,
    ATTACKED_WEIGHT, BLIND_HIT_WEIGHT, CONTACT_WEIGHT, DESTROYED_WEIGHT, MINE_WEIGHT,
    SABOTAGE_WEIGHT, SUSPICION_CAP, SUSPICION_DECAY_STEP, SUSPICION_GAIN, THREAT_CAP,
    THREAT_DECAY_STEP, VISIBLE_WEIGHT,
};
pub use profile::{SearchDomain, ThreatProfile, THREAT_PROFILES};
pub use recon::{
    choose_recon_domain, proactive_recon_probes, recon_anchor_score, recon_probes,
    recon_suspicion_score, recon_weight, recon_weight_of, recon_weights, select_recon_probe,
    ReconAnchor, ReconKnowledge, RECON_ANCHOR_GAIN, RECON_BASE, RECON_CAP, RECON_DOMAIN_GAIN,
    RECON_SUSPICION_GAIN, RECON_THREAT_GAIN,
};
pub use settings::{
    ConjunctureSettings, ALARM_COOLDOWN_TURNS, ALARM_FORCE, ALARM_MIN_TYPES, ALARM_TOTAL,
    ALARM_TURN_DELTA, ALARM_TYPE_WEIGHT, CONJUNCTURE_DEFENSE_BIAS,
};
pub use types::{
    AlarmLevel, AlarmSignal, AlarmTrigger, DefenseCountermeasure, ReconDomain, ReconProbe,
    ThreatConjuncture, ThreatType,
};

#[cfg(test)]
#[path = "conjuncture_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "alarm_tests.rs"]
mod alarm_tests;

#[cfg(test)]
#[path = "recon_tests.rs"]
mod recon_tests;

#[cfg(test)]
#[path = "defense_tests.rs"]
mod defense_tests;

#[cfg(test)]
#[path = "fold_tests.rs"]
mod fold_tests;
