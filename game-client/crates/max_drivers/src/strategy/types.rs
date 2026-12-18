//! The strategic layer's value types (`docs/ai/strategic-layer-design.md` §3.1).
//!
//! `Strategy` is the layer's own enum of the ten oracle postures; the conversion to
//! and from [`AiStrategy`] is lossless today, so the trees and the profile tables keep
//! speaking the engine's vocabulary while a future additive posture (a `Recover`, say)
//! does not force an engine edit (N3, D2).

use max_core::enums::{AiStrategy, Opponent};
use max_core::observer::AiVisibleEventKind;

use crate::bt::blackboard::ValueWeights;
use crate::bt::profile::StrategyProfile;
use crate::conjuncture::{AlarmLevel, ConjunctureSettings, ThreatType};

use super::rules::{
    AIR_MANY_CONTINENTS, AIR_MEAN_SMALL_CELLS, HUGE_LAND_CELLS, SEA_WATER_BONUS_CAP,
    SEA_WATER_BONUS_DIVISOR, WATER_MIN_PER_MILLE,
};

/// The strategic posture the layer selects.
///
/// The vocabulary is the oracle's (`AiStrategyType`, `enums.hpp:306-318`,
/// `docs/ai/strategies-oracle.md` §1); the declaration order **is** the tie-break
/// order of [`super::select_strategy`], so it must stay the C++ order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Strategy {
    /// The unresolved state — never a played posture (`strategies-oracle.md` §4).
    Random,
    /// The turtle: turrets, mines, a held base.
    Defensive,
    /// The missile screen: MissileCrawler / MissileCruiser, RANGE first.
    Missiles,
    /// The air force: the `AIRPLT` chain and the Fighter/Bomber cohort.
    Air,
    /// The fleet: isolated continents and the `SHIPYARD` chain.
    Sea,
    /// The cheap horde of Scouts.
    ScoutHorde,
    /// The armor mass.
    TankHorde,
    /// The tempo: AssaultGun groups.
    FastAttack,
    /// The balanced Tank + MissileCrawler mix — the owner-decided default.
    CombinedArms,
    /// The slow stealth play: Infiltrator / Submarine.
    Espionage,
}

impl Strategy {
    /// Number of strategies (`AI_STRATEGY_MAX` = 10).
    pub const COUNT: usize = 10;

    /// The fixed declaration order (the oracle's enum order).
    pub const ALL: [Strategy; Self::COUNT] = [
        Strategy::Random,
        Strategy::Defensive,
        Strategy::Missiles,
        Strategy::Air,
        Strategy::Sea,
        Strategy::ScoutHorde,
        Strategy::TankHorde,
        Strategy::FastAttack,
        Strategy::CombinedArms,
        Strategy::Espionage,
    ];

    /// The index of the strategy in [`Self::ALL`] (the score-array slot).
    pub const fn index(self) -> usize {
        self as usize
    }

    /// The oracle name (`ScoutHorde`, `FastAttack`, …) — the log and HUD vocabulary
    /// (`docs/ai/glossary.md` notation rules: oracle names, never nicknames).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Random => "Random",
            Self::Defensive => "Defensive",
            Self::Missiles => "Missiles",
            Self::Air => "Air",
            Self::Sea => "Sea",
            Self::ScoutHorde => "ScoutHorde",
            Self::TankHorde => "TankHorde",
            Self::FastAttack => "FastAttack",
            Self::CombinedArms => "CombinedArms",
            Self::Espionage => "Espionage",
        }
    }

    /// The settings token of the strategy (`scout_horde`, …).
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Random => "random",
            Self::Defensive => "defensive",
            Self::Missiles => "missiles",
            Self::Air => "air",
            Self::Sea => "sea",
            Self::ScoutHorde => "scout_horde",
            Self::TankHorde => "tank_horde",
            Self::FastAttack => "fast_attack",
            Self::CombinedArms => "combined_arms",
            Self::Espionage => "espionage",
        }
    }
}

impl From<AiStrategy> for Strategy {
    fn from(strategy: AiStrategy) -> Self {
        match strategy {
            AiStrategy::Random => Self::Random,
            AiStrategy::Defensive => Self::Defensive,
            AiStrategy::Missiles => Self::Missiles,
            AiStrategy::Air => Self::Air,
            AiStrategy::Sea => Self::Sea,
            AiStrategy::ScoutHorde => Self::ScoutHorde,
            AiStrategy::TankHorde => Self::TankHorde,
            AiStrategy::FastAttack => Self::FastAttack,
            AiStrategy::CombinedArms => Self::CombinedArms,
            AiStrategy::Espionage => Self::Espionage,
        }
    }
}

impl From<Strategy> for AiStrategy {
    fn from(strategy: Strategy) -> Self {
        match strategy {
            Strategy::Random => Self::Random,
            Strategy::Defensive => Self::Defensive,
            Strategy::Missiles => Self::Missiles,
            Strategy::Air => Self::Air,
            Strategy::Sea => Self::Sea,
            Strategy::ScoutHorde => Self::ScoutHorde,
            Strategy::TankHorde => Self::TankHorde,
            Strategy::FastAttack => Self::FastAttack,
            Strategy::CombinedArms => Self::CombinedArms,
            Strategy::Espionage => Self::Espionage,
        }
    }
}

impl std::fmt::Display for Strategy {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.name())
    }
}

/// Per-strategy utility scores — the oracle's
/// `uint16_t strategy_scores[AI_STRATEGY_MAX]` (`aiplayer.cpp:3725`), `u16` like the
/// oracle's own unit (`strategic-layer-design.md` §3.1, D2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StrategyScores {
    /// `scores[i]` — the score of the i-th [`Strategy`] (declaration order).
    pub scores: [u16; Strategy::COUNT],
}

impl StrategyScores {
    /// Every score zero (the oracle zeroes the table at `aiplayer.cpp:3761-3763`).
    pub const ZERO: Self = Self {
        scores: [0; Strategy::COUNT],
    };

    /// The score of `strategy`.
    pub const fn score(&self, strategy: Strategy) -> u16 {
        self.scores[strategy.index()]
    }

    /// Writes the score of `strategy`.
    pub fn set(&mut self, strategy: Strategy, score: u16) {
        self.scores[strategy.index()] = score;
    }

    /// The oracle's `total_score` (`aiplayer.cpp:3936`).
    pub fn total(&self) -> u32 {
        self.scores.iter().map(|score| u32::from(*score)).sum()
    }

    /// The strategies with a positive score, in declaration order.
    pub fn positive(&self) -> impl Iterator<Item = Strategy> + '_ {
        Strategy::ALL
            .into_iter()
            .filter(|strategy| self.score(*strategy) > 0)
    }
}

/// The compiled decision the trees consume — the owner's `blackboard.current_strategy`
/// (`strategic-layer-design.md` §3.1, §3.3).
///
/// The enum tag alone would force every subtree to re-derive its parameters;
/// [`super::apply_directive`] computes the profile once per evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Directive {
    /// The selected posture.
    pub strategy: Strategy,
    /// The static strategy data the trees already know (`bt::profile::StrategyProfile`).
    pub profile: StrategyProfile,
}

impl Directive {
    /// The directive of `strategy` — a pure mapping (`StrategyProfile::for_strategy`).
    pub fn for_strategy(strategy: Strategy) -> Self {
        Self {
            strategy,
            profile: StrategyProfile::for_strategy(strategy.into()),
        }
    }

    /// [`Directive::for_strategy`] with the slot's value-weight override
    /// (`playact-adoption.md` §5): a tuned mission replaces the strategy's default
    /// `ValueWeights` without rebuilding the rules.
    pub fn for_strategy_with_settings(strategy: Strategy, settings: &StrategySettings) -> Self {
        let mut directive = Self::for_strategy(strategy);

        if let Some(value) = settings.value_override() {
            directive.profile.value = value;
        }

        directive
    }
}

/// Why an evaluation ran (`strategic-layer-design.md` §3.1, D4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrategyTrigger {
    /// The first evaluation: writes the configured baseline, no scoring (§4.2).
    MatchStart,
    /// The regular cadence of `n` turns (`TurnStart`; §4.2).
    TurnStart {
        /// The configured cadence `N`.
        n: u32,
    },
    /// A strategically significant event of the journal (§4.3).
    Event {
        /// The latest significant event kind of the window.
        kind: AiVisibleEventKind,
    },
    /// A sharp jump in the conjuncture threat fold (§7 of
    /// `docs/ai/defense-conjuncture-strategy.md`): a forced pass inside the switch
    /// cooldown, with the level deciding bias or hard override.
    Alarm {
        /// The alarm severity that fired.
        level: AlarmLevel,
    },
}

/// Diagnostics + the determinism anchor: what the last evaluation saw
/// (`strategic-layer-design.md` §3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StrategyDecision {
    /// The scores the choice was made from (`StrategyScores::ZERO` at `MatchStart`).
    pub scores: StrategyScores,
    /// The chosen strategy.
    pub strategy: Strategy,
    /// Why the evaluation ran.
    pub trigger: StrategyTrigger,
    /// The view's turn counter at the evaluation.
    pub turn: i32,
    /// The blackboard's state version at the evaluation.
    pub seq: u64,
    /// The journal serial consumed by the evaluation (the event-queue anchor, §4.3).
    pub journal_seq: u64,
    /// `true` when an override forced this evaluation: the R3 override (S1
    /// divergence, `docs/ai/strategy-triggers.md` §2) or the conjuncture alarm
    /// (`StrategyTrigger::Alarm`); the trigger tells them apart. The alarm has its
    /// own rate limit and never consumes the R3 counter.
    pub overridden: bool,
}

/// The per-slot settings of the strategic layer (`strategic-layer-design.md` §7.1).
///
/// Parsed from [`crate::DriverConfig::settings`] (the opaque text the host passes
/// through, N11). The layer is **off by default**: the shipped behavior is today's
/// fixed [`StrategyProfile`], so no existing gate moves (§2, §9).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StrategySettings {
    /// The raw settings text — the opaque host contract (N11). The strategy itself is
    /// no longer named here: it comes from [`Self::opponent`] and the map analysis.
    pub raw: String,
    /// The difficulty class of the match (`Opponent`, the oracle's `opponent_class`,
    /// `aiplayer.cpp:3763`). It gates the score table exactly like the oracle
    /// (`:3765-3804`, `:3847-3880`), so the starting strategy follows the game
    /// difficulty rather than `settings.jsonc` or the team clan.
    pub opponent: Opponent,
    /// The layer runs at all. Off unless the settings say `"strategy":"auto"` or
    /// carry `"strategic":{"enabled":true}`.
    pub enabled: bool,
    /// The regular cadence `N` in turns (owner decision: 10 — `strategy-triggers.md` §3).
    pub n: u32,
    /// Hysteresis `X`: the flat bonus the incumbent keeps on the 0…10 scale (owner
    /// decision: 2 — `strategy-triggers.md` §2). A challenger needs `X + 1` net.
    pub min_score_margin: i32,
    /// The cooldown: turns the incumbent must have held before it may be switched out
    /// (owner decision: 10 — `strategy-triggers.md` §2, the `min_stable_turns` of the
    /// glossary).
    pub min_stable_turns: i32,
    /// The oracle's weighted roll (`aiplayer.cpp:3943-3953`) replaces the deterministic
    /// maximum. Off by default: the roll consumes the driver RNG and the design keeps
    /// the pure selection as the reference (§3.2).
    pub allow_roll: bool,
    /// The first turn of the evaluation window (owner decision: 10 —
    /// `strategy-triggers.md` §2).
    pub window_min: i32,
    /// The last turn of the evaluation window (owner decision: 40).
    pub window_max: i32,
    // — The map-aware score tuners (`docs/ai/map-aware-strategy.md` §3.2) —
    /// Rule 1: below this water share (per-mille) `Sea` is blocked.
    pub water_min_per_mille: u32,
    /// Rule 2: one point of `Sea` bonus per this many extra per-mille.
    pub sea_water_bonus_divisor: u32,
    /// Rule 2: the `Sea` water bonus cap.
    pub sea_water_bonus_cap: i32,
    /// Rule 4: an average continent at or below this cell count is small.
    pub air_mean_small_cells: u32,
    /// Rule 4: at least this many viable continents counts as many.
    pub air_many_continents: u32,
    /// Rule 8: one continent at least this large reinforces the land postures.
    pub huge_land_cells: u32,
    // — The conjuncture layer's tunables (`defense-conjuncture-strategy.md` §7) —
    /// The alarm thresholds and the alarm's `Defensive` bias. The defaults are the
    /// §2.4 constants; the settings text tunes them by field name.
    pub conjuncture: ConjunctureSettings,
    // — The value-function weights (`playact-adoption.md` §5) —
    /// The slot's value-function weight block (defaults: the former `scoring.rs`
    /// constants). A mission tunes `V(c)` and `P(t)` without a rebuild.
    pub value: ValueWeights,
    /// `true` when the settings text carried at least one value-weight key.
    pub value_overridden: bool,
}

impl Default for StrategySettings {
    fn default() -> Self {
        Self {
            raw: String::new(),
            opponent: Opponent::Average,
            enabled: false,
            n: DEFAULT_CADENCE,
            min_score_margin: DEFAULT_SCORE_MARGIN,
            min_stable_turns: DEFAULT_MIN_STABLE_TURNS,
            allow_roll: false,
            window_min: DEFAULT_WINDOW_MIN,
            window_max: DEFAULT_WINDOW_MAX,
            water_min_per_mille: WATER_MIN_PER_MILLE,
            sea_water_bonus_divisor: SEA_WATER_BONUS_DIVISOR,
            sea_water_bonus_cap: SEA_WATER_BONUS_CAP,
            air_mean_small_cells: AIR_MEAN_SMALL_CELLS,
            air_many_continents: AIR_MANY_CONTINENTS,
            huge_land_cells: HUGE_LAND_CELLS,
            conjuncture: ConjunctureSettings::default(),
            value: ValueWeights::DEFAULT,
            value_overridden: false,
        }
    }
}

/// Default regular cadence `N` (`strategy-triggers.md` §3: 10 turns).
pub const DEFAULT_CADENCE: u32 = 10;
/// Default hysteresis `X` (`strategy-triggers.md` §2: +2).
pub const DEFAULT_SCORE_MARGIN: i32 = 2;
/// Default cooldown (`strategy-triggers.md` §2: 10 turns).
pub const DEFAULT_MIN_STABLE_TURNS: i32 = 10;
/// First turn of the default evaluation window.
pub const DEFAULT_WINDOW_MIN: i32 = 10;
/// Last turn of the default evaluation window (a 50-turn match: the last ten turns
/// belong to the finish-off branch, `bt/driver.rs:180-193`).
pub const DEFAULT_WINDOW_MAX: i32 = 40;

impl StrategySettings {
    /// The settings of a **disabled** layer (the shipped default).
    pub fn disabled() -> Self {
        Self::default()
    }

    /// The owner-decided defaults, enabled (`n` = 10, X = 2, cooldown 10, window 10…40).
    pub fn enabled() -> Self {
        Self {
            enabled: true,
            ..Self::default()
        }
    }

    /// The settings text of a `bt-tree` slot: the strategic layer on, the match
    /// difficulty in the oracle's `opponent` slot.
    ///
    /// The port passes `LocalSetup::opponent` through this constructor, so the driver
    /// sees the same difficulty class `AiPlayer::SelectStrategy` reads
    /// (`aiplayer.cpp:3763`). The strategy itself is not named: it is the
    /// difficulty-gated analysis of [`super::starting_strategy`].
    pub fn slot_settings(opponent: Opponent) -> String {
        format!(
            "{{\"strategy\":\"auto\",\"opponent\":{}}}",
            u8::from(opponent)
        )
    }

    /// Parses the driver settings text.
    ///
    /// The accepted shape is flat, additive and optional:
    ///
    /// ```text
    /// {"strategy":"auto","opponent":2,"strategic":{"enabled":true,"n":10,
    ///  "min_score_margin":2,"min_stable_turns":10,"allow_roll":false}}
    /// ```
    ///
    /// `"strategy":"auto"` enables the layer with the defaults; the starting strategy
    /// is then the **difficulty-gated map analysis** (§4.2, [`Self::opponent`]), not a
    /// name from the file or the slot clan. An explicit strategy token is accepted for
    /// compatibility but does not select a profile: the difficulty owns the start.
    /// Malformed text is the disabled default — the host's text is opaque to the layer
    /// (N11).
    ///
    /// The conjuncture tunables are optional too, keyed by the
    /// [`ConjunctureSettings`] field names: `alarm_min_types`, `alarm_type_weight`,
    /// `alarm_turn_delta`, `alarm_total`, `alarm_force`, `alarm_cooldown_turns` and
    /// `defense_bias`. A negative value is not a threshold and keeps the default; zero
    /// is a valid tunable (it disables the trigger or the bias).
    pub fn from_settings(settings: &str) -> Self {
        let mut parsed = Self {
            raw: settings.to_string(),
            ..Self::default()
        };

        let auto =
            token_setting(settings, "strategy").is_some_and(|token| normalize(token) == "auto");
        let strategic = settings.contains("\"strategic\"");
        let enabled_by_block = strategic && bool_setting(settings, "enabled") == Some(true);

        parsed.enabled = auto || enabled_by_block;

        if let Some(value) = number_setting(settings, "opponent") {
            parsed.opponent = u8::try_from(value)
                .ok()
                .and_then(|raw| Opponent::try_from(raw).ok())
                .unwrap_or(Opponent::Average);
        }

        if let Some(n) = number_setting(settings, "n") {
            parsed.n = u32::try_from(n).unwrap_or(DEFAULT_CADENCE).clamp(1, 100);
        }
        if let Some(margin) = number_setting(settings, "min_score_margin") {
            parsed.min_score_margin = margin.max(0);
        }
        if let Some(stable) = number_setting(settings, "min_stable_turns") {
            parsed.min_stable_turns = stable.max(0);
        }
        if let Some(roll) = bool_setting(settings, "allow_roll") {
            parsed.allow_roll = roll;
        }
        if let Some(min) = number_setting(settings, "window_min") {
            parsed.window_min = min.max(0);
        }
        if let Some(max) = number_setting(settings, "window_max") {
            parsed.window_max = max.max(parsed.window_min);
        }

        // The map-aware tuners (`map-aware-strategy.md` §3.2): each key is optional and
        // falls back to the §3.2 default. A negative value is not a water share or a cell
        // count, so the parser keeps the default instead of clamping at zero.
        if let Some(value) = number_setting(settings, "water_min_per_mille") {
            parsed.water_min_per_mille = u32::try_from(value).unwrap_or(WATER_MIN_PER_MILLE);
        }
        if let Some(value) = number_setting(settings, "sea_water_bonus_divisor") {
            parsed.sea_water_bonus_divisor = u32::try_from(value)
                .unwrap_or(SEA_WATER_BONUS_DIVISOR)
                .max(1);
        }
        if let Some(value) = number_setting(settings, "sea_water_bonus_cap") {
            parsed.sea_water_bonus_cap = value.max(0);
        }
        if let Some(value) = number_setting(settings, "air_mean_small_cells") {
            parsed.air_mean_small_cells = u32::try_from(value).unwrap_or(AIR_MEAN_SMALL_CELLS);
        }
        if let Some(value) = number_setting(settings, "air_many_continents") {
            parsed.air_many_continents = u32::try_from(value).unwrap_or(AIR_MANY_CONTINENTS).max(1);
        }
        if let Some(value) = number_setting(settings, "huge_land_cells") {
            parsed.huge_land_cells = u32::try_from(value).unwrap_or(HUGE_LAND_CELLS);
        }

        // The conjuncture tunables (`defense-conjuncture-strategy.md` §7): each key is
        // optional; a negative value keeps the default, zero stays a valid tunable.
        if let Some(value) = number_setting(settings, "alarm_min_types") {
            parsed.conjuncture.alarm_min_types = usize::try_from(value)
                .unwrap_or(parsed.conjuncture.alarm_min_types)
                .min(ThreatType::COUNT);
        }
        if let Some(value) = number_setting(settings, "alarm_type_weight") {
            if value >= 0 {
                parsed.conjuncture.alarm_type_weight = value;
            }
        }
        if let Some(value) = number_setting(settings, "alarm_turn_delta") {
            if value >= 0 {
                parsed.conjuncture.alarm_turn_delta = value;
            }
        }
        if let Some(value) = number_setting(settings, "alarm_total") {
            if value >= 0 {
                parsed.conjuncture.alarm_total = value;
            }
        }
        if let Some(value) = number_setting(settings, "alarm_force") {
            if value >= 0 {
                parsed.conjuncture.alarm_force = value;
            }
        }
        if let Some(value) = number_setting(settings, "alarm_cooldown_turns") {
            if value >= 0 {
                parsed.conjuncture.alarm_cooldown_turns = value;
            }
        }
        if let Some(value) = number_setting(settings, "defense_bias") {
            if value >= 0 {
                parsed.conjuncture.defense_bias = value;
            }
        }

        // The value-function weights (`playact-adoption.md` §5): each key is optional
        // and keeps the default when absent; a negative weight is valid (the sign
        // lives in the weight). Any key marks the block as a slot override.
        if let Some(value) = number_setting(settings, "value_threat") {
            parsed.value.threat = value;
            parsed.value_overridden = true;
        }
        if let Some(value) = number_setting(settings, "value_resource") {
            parsed.value.resource = value;
            parsed.value_overridden = true;
        }
        if let Some(value) = number_setting(settings, "value_proximity") {
            parsed.value.proximity = value;
            parsed.value_overridden = true;
        }
        if let Some(value) = number_setting(settings, "value_front") {
            parsed.value.front = value;
            parsed.value_overridden = true;
        }
        if let Some(value) = number_setting(settings, "value_connectivity") {
            parsed.value.connectivity = value;
            parsed.value_overridden = true;
        }
        if let Some(value) = number_setting(settings, "value_flat") {
            parsed.value.flat = value;
            parsed.value_overridden = true;
        }
        if let Some(value) = number_setting(settings, "target_priority") {
            parsed.value.target_priority = value;
            parsed.value_overridden = true;
        }
        if let Some(value) = number_setting(settings, "target_worth") {
            parsed.value.target_worth = value;
            parsed.value_overridden = true;
        }
        if let Some(value) = number_setting(settings, "target_distance") {
            parsed.value.target_distance = value;
            parsed.value_overridden = true;
        }
        if let Some(value) = number_setting(settings, "target_damage") {
            parsed.value.target_damage = value;
            parsed.value_overridden = true;
        }

        parsed
    }

    /// The slot's value-weight override, or `None` when the settings text tuned no
    /// value weight (the strategy's own default then applies).
    pub fn value_override(&self) -> Option<ValueWeights> {
        self.value_overridden.then_some(self.value)
    }
}

/// ASCII-lowercase alphanumeric form of a settings token (`Scout_Horde` → `scouthorde`).
fn normalize(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

/// The raw string value of `"key"` in the settings text.
fn token_setting<'a>(settings: &'a str, key: &str) -> Option<&'a str> {
    let start = settings.find(&format!("\"{key}\""))?;
    let pair = &settings[start..];
    let colon = pair.find(':')?;
    let rest = pair[colon + 1..].trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;

    Some(&rest[..end])
}

/// The integer value of `"key"` in the settings text.
fn number_setting(settings: &str, key: &str) -> Option<i32> {
    let start = settings.find(&format!("\"{key}\""))?;
    let pair = &settings[start..];
    let colon = pair.find(':')?;
    let rest = pair[colon + 1..].trim_start();
    let end = rest
        .find(|character: char| !(character.is_ascii_digit() || character == '-'))
        .unwrap_or(rest.len());
    let number = rest[..end].trim();

    if number.is_empty() || number == "-" {
        return None;
    }

    number.parse().ok()
}

/// The boolean value (`true`/`false`) of `"key"` in the settings text.
fn bool_setting(settings: &str, key: &str) -> Option<bool> {
    let start = settings.find(&format!("\"{key}\""))?;
    let pair = &settings[start..];
    let colon = pair.find(':')?;
    let rest = pair[colon + 1..].trim_start();

    if rest.starts_with("true") {
        Some(true)
    } else if rest.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

/// The significant-event table of `strategic-layer-design.md` §4.3: the events that
/// make an evaluation due at the slot's nearest `TurnStart`.
///
/// `Phase` is not here — it only feeds the cadence; `UnitAttacked`, `Industry`, `Chat`,
/// `OrderRejected` and `AttackAggregate` are deliberately absent (the trees react to
/// them, §4.3); `EnemyCompositionAggregate` is the CG-2 census carrier and does not
/// itself trigger (the census is read by every pass).
pub const SIGNIFICANT_EVENTS: &[AiVisibleEventKind] = &[
    AiVisibleEventKind::EnemySpotted,
    AiVisibleEventKind::EnemyLost,
    AiVisibleEventKind::UnitDestroyed,
    AiVisibleEventKind::Production,
    AiVisibleEventKind::Research,
    AiVisibleEventKind::Sabotage,
    AiVisibleEventKind::MinefieldSpotted,
    AiVisibleEventKind::ResourceOpenAggregate,
];

/// Whether `kind` is on the significance table above.
pub fn is_significant(kind: AiVisibleEventKind) -> bool {
    SIGNIFICANT_EVENTS.contains(&kind)
}
