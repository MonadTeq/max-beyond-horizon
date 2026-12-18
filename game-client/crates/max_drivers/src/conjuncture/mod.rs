//! The **conjuncture layer** of the driver AI
//! (`docs/ai/defense-conjuncture-strategy.md` §2–§5).
//!
//! The layer between the goal layer and the strategic layer: the momentary threat
//! posture decomposed into four [`ThreatType`]s (Naval, Air, Ground, Infiltration),
//! each with a proactive reconnaissance task and a per-type defense
//! countermeasure. It owns no simulation access and no new command vocabulary; it
//! only re-weights existing tasks and biases the existing posture scorer.
//!
//! Phase 1 ships the **structures and the static per-type tables** only: the
//! threat types, the event-folded state (`ThreatConjuncture`), the recon and
//! defense records, the alarm signal, the per-type [`ThreatProfile`] table, the
//! pure [`classify`] mapping and [`ConjunctureSettings`]. The event fold, the
//! per-type projection, the goal/strategy integration and the tick-path wiring
//! land in later phases; nothing here runs on the driver tick path yet.
//!
//! All weights are integers, the ties are resolved by the declaration order of
//! [`ThreatType`], and the layer consumes no RNG (§9).

mod classify;
mod profile;
mod settings;
mod types;

pub use classify::classify;
pub use profile::{SearchDomain, ThreatProfile, THREAT_PROFILES};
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
