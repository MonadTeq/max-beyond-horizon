//! The conjuncture layer's value types
//! (`docs/ai/defense-conjuncture-strategy.md` §2).
//!
//! The four threat types, the event-folded threat state, the recon probe and the
//! defense countermeasure records, and the alarm signal. Everything is owned
//! driver data: integers only, no `serde`, no RNG, outside the snapshot and the
//! CRC (§9). The event fold lives in [`super::fold`], the per-type projection is
//! in [`super::defense`], and the alarm predicate in [`super::alarm`].

use max_core::enums::UnitType;
use max_core::geo::Point;

/// The four threat types the conjuncture defends against.
///
/// Declaration order is the tie-break order (the `NeedKind::ALL` precedent,
/// `goal/types.rs:75`); [`ThreatType::ALL`] and [`ThreatType::index`] keep it
/// explicit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ThreatType {
    /// Enemy ships and the sea they own (Escort/Corvette/Gunboat/Submarine/...).
    Naval,
    /// Enemy aircraft (Fighter/Bomber/AirTransport/AWAC/...).
    Air,
    /// Enemy land army and turrets (Tank/AssaultGun/MissileCrawler/... + turrets).
    Ground,
    /// The stealth perimeter threat — Infiltrator/Infantry. Radar does **not** see it.
    Infiltration,
}

impl ThreatType {
    /// Number of threat types.
    pub const COUNT: usize = 4;

    /// The fixed declaration order (the tie-break order).
    pub const ALL: [ThreatType; Self::COUNT] = [
        ThreatType::Naval,
        ThreatType::Air,
        ThreatType::Ground,
        ThreatType::Infiltration,
    ];

    /// The index of the type in [`Self::ALL`] (the weight and score slot).
    pub const fn index(self) -> usize {
        self as usize
    }

    /// The type's report/log name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Naval => "Naval",
            Self::Air => "Air",
            Self::Ground => "Ground",
            Self::Infiltration => "Infiltration",
        }
    }
}

/// The momentary threat posture, folded over the event journal (slow) and read per
/// tick through the per-type projection (fast).
///
/// `threat` is the *current* danger of a type; `suspicion` is the *latent* "the
/// enemy fields this type" knowledge that survives fog and drives proactive recon
/// and pre-emptive defense. The type is slot-local `AiBlackboard` data, outside
/// the snapshot by construction (N2, §9).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ThreatConjuncture {
    /// Per-type threat weight — the event fold.
    pub threat: [i32; ThreatType::COUNT],
    /// Per-type suspicion (cumulative census, capped) — "the enemy fields type T".
    pub suspicion: [i32; ThreatType::COUNT],
    /// The threat delta accumulated inside the current turn window (the alarm's
    /// "sharp jump" input). Reset at every `Phase`.
    pub turn_delta: [i32; ThreatType::COUNT],
    /// Events folded (the determinism anchor, like `WeightState.serial`).
    pub serial: u64,
    /// The turn of the last `Phase` decay.
    pub last_decay_turn: i32,
    /// The last alarm raised (the log/report anchor), `None` when quiet.
    pub alarm: Option<AlarmSignal>,
}

/// The proactive reconnaissance of one type: what to look with and where.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReconProbe {
    /// The type the probe searches for.
    pub threat_type: ThreatType,
    /// The own searcher type (`Escort`, `Awac`, `Scanner`, `Scout`, `Infiltrator`...).
    pub searcher: UnitType,
    /// The probe target class (the "even if nothing is visible" target).
    pub domain: ReconDomain,
    /// The probe weight (`recon_weight(T)`).
    pub weight: i32,
}

/// The candidate class a proactive probe targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReconDomain {
    /// Re-confirm a known anchor cell (highest priority).
    Anchor {
        /// The anchor cell.
        cell: Point,
    },
    /// A suspicion cell from the census (`EnemyCompositionAggregate.last_seen_seq`).
    Suspicion {
        /// The suspicion cell.
        cell: Point,
    },
    /// The unknown-domain sweep: nearest unscouted cell of the type's domain.
    Frontier,
}

/// The defense countermeasure of one type — what to build/keep against it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DefenseCountermeasure {
    /// The type the countermeasure answers.
    pub threat_type: ThreatType,
    /// The reserve pool(s) and the turret/structure this type is defended with.
    pub units: &'static [UnitType],
    /// `defense_weight(T)`.
    pub weight: i32,
}

/// Why the alarm fired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlarmTrigger {
    /// Several types accumulated at once in the same turn window (fleet + air +
    /// saboteurs): at least `ALARM_MIN_TYPES` types each at least
    /// `ALARM_TYPE_WEIGHT`.
    MultiType,
    /// The per-turn accumulated threat delta crossed `ALARM_TURN_DELTA`.
    TurnDelta {
        /// The accumulated per-turn delta.
        delta: i32,
    },
    /// The accumulated threat total crossed the level-1 `ALARM_TOTAL` (Evaluate) or
    /// the level-2 `ALARM_FORCE` (Force) threshold.
    Accumulated {
        /// The accumulated threat total.
        total: i32,
    },
}

/// The alarm the conjuncture raised for the strategic layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlarmSignal {
    /// The alarm level.
    pub level: AlarmLevel,
    /// The threshold that fired.
    pub trigger: AlarmTrigger,
    /// The types that triggered it (declaration order).
    pub types: [Option<ThreatType>; ThreatType::COUNT],
    /// The number of types in `types`.
    pub types_len: usize,
    /// The turn the alarm fired (the log anchor).
    pub turn: i32,
}

/// The severity of an alarm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlarmLevel {
    /// Evaluate now (cooldown bypass + `Defensive` bias); the scorer still decides.
    Evaluate,
    /// Hard override: force `Defensive` regardless of the score comparison.
    Force,
}
