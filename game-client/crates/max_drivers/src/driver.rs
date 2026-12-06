//! The driver contract: [`PlayerDriver`] and its value types.
//!
//! `ai-plugin-design.md` §4.1. The contract is a **synchronous poll**: the host
//! calls it once per frame/turn, the driver owns whatever background work it needs
//! (an LLM adapter holds its own tokio task and drops results into an internal
//! queue). That keeps the trait object-safe, usable from a WASM host (phase F4) and
//! perfectly predictable on the host side; all **time** belongs to the host
//! (§4.1, N6/N9) — the driver does not know a timeout exists.

use std::fmt;

use max_core::input::Command;
use max_core::observer::PlayerView;
use max_core::team::TeamId;
use max_core::victory::WinLossStatus;

use crate::manifest::DriverManifest;
use crate::ownership::OrderLimits;

/// Version of the driver contract this build speaks (N10).
///
/// A driver declares the range it supports in [`DriverManifest::api_min`] /
/// [`DriverManifest::api_max`]; [`crate::DriverHost::install`] refuses a driver whose
/// range does not contain this value.
pub const DRIVER_API_VERSION: u16 = 1;

/// Id of the port's own AI. It is **not** a [`PlayerDriver`] in this crate (the
/// built-in AI lives inside `max_core` and is not migrated, `ai-plugin-design.md`
/// §9.5 variant (a)); the id exists so that a slot configuration can name it.
pub const BUILTIN_DRIVER_ID: &str = "builtin";

/// Stable driver identifier (`"builtin"`, `"plugin.scripted-demo"`,
/// `"llm.deepseek-chat"`, …).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DriverId(String);

impl DriverId {
    /// Creates an id.
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// The id as a string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The port's own AI id ([`BUILTIN_DRIVER_ID`]).
    pub fn builtin() -> Self {
        Self::new(BUILTIN_DRIVER_ID)
    }
}

impl fmt::Display for DriverId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl From<&str> for DriverId {
    fn from(id: &str) -> Self {
        Self::new(id)
    }
}

impl From<String> for DriverId {
    fn from(id: String) -> Self {
        Self::new(id)
    }
}

/// Boundary a driver is told about (`DriverPhase` in the design).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriverPhase {
    /// Match setup: slot, clan, settings.
    MatchStart,
    /// Landing-site / supply selection (packets 12/14).
    SiteSelect,
    /// Deployment of the starting army (packet 14).
    Deploy,
    /// The slot's turn starts — the only point where a turn-based driver begins to
    /// think (`ai-plugin-design.md` §4.1).
    TurnStart,
    /// Optional mid-turn world change during the slot's turn (real time).
    TurnTick,
    /// The slot's turn ended.
    TurnEnd,
    /// The match ended for this slot.
    MatchEnd(WinLossStatus),
}

/// What the driver reports about itself (diagnostics, fallback trigger).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DriverStatus {
    /// Idle and healthy.
    Ready,
    /// Working (an LLM is thinking, a script is planning).
    Working,
    /// The adapter failed (API error, internal error) — the host falls back.
    Failed {
        /// Human-readable reason (log/HUD).
        message: String,
    },
}

impl DriverStatus {
    /// Whether the status asks the host for the fallback ladder.
    pub fn is_failed(&self) -> bool {
        matches!(self, Self::Failed { .. })
    }
}

/// What the driver asks the host to do with the turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriverSignal {
    /// Turn based: the batch is complete, close the turn.
    EndTurn,
    /// Turn based: skip the turn without orders.
    Pass,
}

/// Why a driver could not be installed/configured, or why it failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DriverError {
    /// The manifest's API range does not contain [`DRIVER_API_VERSION`].
    ApiVersion {
        /// `api_min` of the manifest.
        api_min: u16,
        /// `api_max` of the manifest.
        api_max: u16,
    },
    /// The driver declares the unfair observation but the build does not carry it.
    UnfairModeUnavailable,
    /// The driver id is already taken by another slot/installation.
    DuplicateId(String),
    /// The driver itself refused the configuration.
    Rejected(String),
}

impl fmt::Display for DriverError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ApiVersion { api_min, api_max } => write!(
                formatter,
                "driver API {api_min}..={api_max} does not include the host API {DRIVER_API_VERSION}"
            ),
            Self::UnfairModeUnavailable => formatter.write_str(
                "the driver requires the unfair observation mode, which this build does not carry",
            ),
            Self::DuplicateId(id) => write!(formatter, "driver id {id} is already installed"),
            Self::Rejected(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for DriverError {}

/// The per-slot driver configuration the host passes to
/// [`PlayerDriver::configure`] (`DriverConfig` in the design).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverConfig {
    /// The slot this driver leads.
    pub slot: TeamId,
    /// Team name for logs/HUD (`LocalSetup::display_name`).
    pub team_name: String,
    /// Adapter settings as JSON text (provider/model/script options). Opaque to the
    /// host: an adapter parses what it needs (`ai-plugin-design.md` §5.3, N11).
    pub settings: String,
    /// Order/chat budgets per turn (the ownership filter enforces them).
    pub limits: OrderLimits,
    /// What the host does on a timeout/failure (§4.5).
    pub fallback: FallbackPolicy,
    /// Turn window in host polls: after this many [`crate::DriverHost::poll_turn`]
    /// calls of one turn the turn is closed with the fallback policy.
    pub turn_timeout_polls: u32,
    /// The seed of the match (`LocalSetup.seed`, the replay header).
    ///
    /// The host derives the driver's own generator from it
    /// (`driver_seed = hash(match_seed, driver_id, slot, DRIVER_API_VERSION)`,
    /// `ai-plugin-design.md` §4.6.6): the driver never reads `GameState::rng` (N2), and a
    /// replay of the match reproduces the driver's dice. Additive (N10): the driver API
    /// version does not change, an adapter that ignores the seed behaves as before.
    pub match_seed: u32,
}

impl DriverConfig {
    /// The default configuration of `slot`: no adapter settings, the default budgets
    /// and the owner-decided fallback ([`FallbackPolicy::BuiltinForTurn`]).
    pub fn for_slot(slot: TeamId) -> Self {
        Self {
            slot,
            team_name: String::new(),
            settings: String::new(),
            limits: OrderLimits::default(),
            fallback: FallbackPolicy::default(),
            turn_timeout_polls: DEFAULT_TURN_TIMEOUT_POLLS,
            match_seed: 0,
        }
    }

    /// The configuration with the match seed of the driver's own generator (§4.6.6).
    pub fn with_match_seed(mut self, match_seed: u32) -> Self {
        self.match_seed = match_seed;

        self
    }

    /// The configuration with adapter settings as JSON text (§4.1, N11).
    ///
    /// The scripted driver reads its strategy from it
    /// (`{"strategy":"tank_horde"}`, `scripted-ai-training.md` §2.1); the host never
    /// interprets the text.
    pub fn with_settings(mut self, settings: impl Into<String>) -> Self {
        self.settings = settings.into();

        self
    }
}

/// Default turn window of a driver-led turn, in host polls (frames).
///
/// The local match runs one poll per frame at the fixed 60 Hz step, so this is the
/// ten-second window the design describes for a real-time turn
/// (`ai-plugin-design.md` §4.3: "окно хода ≥ 15 с" is the upper bound the oracle
/// timer allows; the driver window is configurable per slot).
pub const DEFAULT_TURN_TIMEOUT_POLLS: u32 = 600;

/// The fallback ladder of `ai-plugin-design.md` §4.5, configured per slot.
///
/// The default is [`FallbackPolicy::BuiltinForTurn`] — the owner decision of
/// 2026-12-01 (§9.0 item 2): the port's own AI plays the turn, so a single-player
/// match stays playable when a driver fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FallbackPolicy {
    /// Close the turn without orders (units stand/watch).
    Pass,
    /// The port's own AI plays exactly this turn (`Ai_BeginTurn` for the slot).
    #[default]
    BuiltinForTurn,
    /// The slot is switched to the port's own AI for the rest of the match.
    BuiltinForMatch,
}

/// Adapter diagnostics for the host's reporting tools (the smoke run, QA, the HUD log).
///
/// The simulation never reads this value and it never enters a snapshot: it is the
/// adapter's own accounting (an LLM's tokens/prompt, a script's plan), surfaced so a
/// headless run can log what the model saw and cost without knowing the concrete
/// driver type. Every drain is a copy; a driver that has nothing to report returns
/// `None` (the default).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DriverReport {
    /// Installed driver id (`llm.deepseek-chat.green`).
    pub id: String,
    /// Display name (the model for an LLM, §6.3).
    pub name: String,
    /// Provider model, if the adapter has one.
    pub model: String,
    /// Turns the driver led.
    pub turns: u32,
    /// Requests the adapter made (LLM calls, script plans).
    pub calls: u32,
    /// Commands accepted by the ownership filter.
    pub commands: u32,
    /// Commands/intents dropped by validation or the filter.
    pub rejected: u32,
    /// Calls that ended in an adapter failure (timeout/refusal/bad reply).
    pub failed_calls: u32,
    /// Input tokens the provider reported (`usage.prompt_tokens`).
    pub input_tokens: u64,
    /// Output tokens the provider reported (`usage.completion_tokens`).
    pub output_tokens: u64,
    /// Reasoning ("thinking") tokens the provider reported
    /// (`usage.completion_tokens_details.reasoning_tokens`).
    ///
    /// They are already part of [`Self::output_tokens`]; the separate counter exists
    /// because the adapter budgets reasoning on its own (owner decision 2026-12-02).
    pub reasoning_tokens: u64,
    /// The last reasoning trace of the model, truncated to the slot's reasoning
    /// limit — **diagnostics only**.
    ///
    /// Never a `Command` and never part of a snapshot: the host may show it in the
    /// game log as its own "AI thinking" entry (the adapter fills it only when the
    /// slot enables the thinking mode; otherwise it is `None` even for a reasoner
    /// model that always answers with a trace).
    pub reasoning: Option<String>,
    /// Local estimate of the last prompt's input tokens.
    pub last_prompt_tokens: u64,
    /// The last compiled prompt (LLM adapters only; the smoke log writes it).
    pub last_prompt: Option<String>,
    /// Debug text of the commands of the last turn (bounded).
    pub recent_commands: Vec<String>,
}

/// An order source that leads one slot.
///
/// The host guarantees: `configure` before the first phase, `shutdown` at the end,
/// and all calls from the application thread (the driver manages its own internal
/// concurrency). `poll` may return an empty list; the host never blocks on it.
pub trait PlayerDriver: Send {
    /// What this driver is: id, version, supported API range, capabilities,
    /// fairness. Checked by [`crate::DriverHost::install`] before the first call.
    fn manifest(&self) -> &DriverManifest;

    /// The contract version the driver implements.
    ///
    /// A method rather than an associated `const` (the design sketch has a const):
    /// an associated constant makes the trait non-object-safe, and the host must be
    /// able to own `Box<dyn PlayerDriver>`. The value is reported in the manifest.
    fn api_version(&self) -> u16 {
        DRIVER_API_VERSION
    }

    /// Initialisation: slot, team name, adapter settings, budgets, fallback policy.
    fn configure(&mut self, config: &DriverConfig) -> Result<(), DriverError>;

    /// Phase boundary: the driver receives a fresh observation and may start long
    /// work (an LLM call) inside itself.
    fn on_phase(&mut self, phase: DriverPhase, view: &PlayerView);

    /// Ready orders of this poll. May be empty.
    fn poll(&mut self, view: &PlayerView) -> Vec<Command>;

    /// Whether the driver wants the host to close the turn (`None` — keep going).
    fn signal(&mut self) -> Option<DriverSignal>;

    /// Diagnostics/status for the UI and the fallback decision.
    fn status(&self) -> DriverStatus;

    /// Adapter diagnostics for headless reports (tokens, prompt, commands).
    ///
    /// Additive: a driver without its own accounting keeps the `None` default, so
    /// the contract and every existing adapter stay unchanged.
    fn report(&self) -> Option<DriverReport> {
        None
    }

    /// Takes the canonical strategic-layer log lines produced since the previous call
    /// (`docs/ai/strategic-layer-risks.md` §4: one line per switch/override, drained by
    /// the host into [`crate::DriverPoll::strategy_log`] and shown in the HUD log).
    ///
    /// Additive: a driver without a strategic layer keeps the empty default, and the
    /// lines are diagnostics — never a `Command`, never part of a snapshot (N2).
    fn take_strategy_log(&mut self) -> Vec<String> {
        Vec::new()
    }

    /// Releases adapter resources. Called once, at the end of the match.
    fn shutdown(&mut self);
}
