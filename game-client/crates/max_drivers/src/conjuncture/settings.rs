//! The conjuncture layer's tunables
//! (`docs/ai/defense-conjuncture-strategy.md` §2.4, §7).
//!
//! The alarm thresholds are tunable data, not canon: the initial values live here
//! as constants and [`ConjunctureSettings::default`] carries them as a value.
//! [`crate::strategy::StrategySettings::from_settings`] parses the same fields
//! from the slot's settings text (the keys are the field names), so a mission can
//! tune the alarm without a rebuild.

/// MultiType: at least this many types must fire at once.
pub const ALARM_MIN_TYPES: usize = 2;
/// MultiType: one type must reach this weight.
pub const ALARM_TYPE_WEIGHT: i32 = 8;
/// TurnDelta: the accumulated per-turn delta must reach this.
pub const ALARM_TURN_DELTA: i32 = 12;
/// Accumulated: the accumulated threat total must reach this.
pub const ALARM_TOTAL: i32 = 24;
/// Force: the accumulated threat total must reach this (level 2).
pub const ALARM_FORCE: i32 = 40;
/// Rate limit: at most one alarm per this many turns.
pub const ALARM_COOLDOWN_TURNS: i32 = 5;
/// The `Defensive` bonus added to the posture score during an alarm pass.
pub const CONJUNCTURE_DEFENSE_BIAS: i32 = 2;

/// The per-slot tunables of the conjuncture layer (`§7`).
///
/// All thresholds are integers; the alarm decision is a pure comparison over
/// them, so the layer stays RNG-free and deterministic (§9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConjunctureSettings {
    /// The MultiType minimum number of firing types.
    pub alarm_min_types: usize,
    /// The MultiType per-type weight threshold.
    pub alarm_type_weight: i32,
    /// The TurnDelta threshold.
    pub alarm_turn_delta: i32,
    /// The Accumulated level-1 threshold.
    pub alarm_total: i32,
    /// The Accumulated level-2 (force) threshold.
    pub alarm_force: i32,
    /// The alarm rate limit in turns.
    pub alarm_cooldown_turns: i32,
    /// The `Defensive` bonus during an alarm pass.
    pub defense_bias: i32,
}

impl Default for ConjunctureSettings {
    fn default() -> Self {
        Self {
            alarm_min_types: ALARM_MIN_TYPES,
            alarm_type_weight: ALARM_TYPE_WEIGHT,
            alarm_turn_delta: ALARM_TURN_DELTA,
            alarm_total: ALARM_TOTAL,
            alarm_force: ALARM_FORCE,
            alarm_cooldown_turns: ALARM_COOLDOWN_TURNS,
            defense_bias: CONJUNCTURE_DEFENSE_BIAS,
        }
    }
}
