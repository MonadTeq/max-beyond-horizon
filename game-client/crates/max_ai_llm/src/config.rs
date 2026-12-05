//! Adapter configuration: provider, per-slot selection (N11), prompt and token budgets.
//!
//! Two layers, both plain JSON so that the host can own them without depending on this
//! crate:
//!
//! * [`SlotProviders`] — the **match-level** document: a default provider plus overrides
//!   keyed by slot (`"RED"`, `"GREEN"`, …). N11 requires that different teams of one
//!   match may run different models (and keys) through the same OpenAI-compatible API,
//!   so the provider is a property of the slot, not of the crate. The host turns one
//!   entry into the `DriverConfig::settings` of that slot
//!   ([`SlotProviders::settings_json_for`](SlotProviders::settings_json_for)).
//! * [`LlmSettings`] — the **slot-level** document the driver parses in
//!   [`PlayerDriver::configure`](max_drivers::PlayerDriver::configure) (the settings are
//!   opaque to the host, §4.1).
//!
//! The API key never enters a log line or a prompt: [`ProviderConfig`] redacts it in
//! `Debug`, and [`ProviderConfig::resolve_key`] reads it from the environment when
//! `api_key_env` is used instead of a literal (§5.5 "the key lives in the host
//! configuration and never reaches the prompt").

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

use max_core::team::TeamId;
use max_drivers::DriverConfig;
use serde::{Deserialize, Serialize};

/// Endpoint of the first provider the design names (DeepSeek, §5.3).
pub const DEFAULT_BASE_URL: &str = "https://api.deepseek.com/v1";
/// Model of the first provider (owner decision 2026-12-02: DeepSeek Flash is
/// the default model for the LLM player).
pub const DEFAULT_MODEL: &str = "deepseek-flash";
/// Per-request HTTP timeout (§5.3: a small retry budget inside the turn window).
pub const DEFAULT_REQUEST_TIMEOUT_MS: u64 = 8_000;
/// Attempts per LLM call, including the first one (§5.3 "retry with backoff").
pub const DEFAULT_MAX_ATTEMPTS: u32 = 3;
/// First retry backoff; doubled per attempt, bounded by the request timeout.
pub const DEFAULT_RETRY_BACKOFF_MS: u64 = 200;
/// Upper bound of the reply (`max_tokens`); a turn batch is small (§5.2).
pub const DEFAULT_MAX_OUTPUT_TOKENS: u32 = 512;
/// Prompt budget of one turn (§5.1: `max_input_tokens`, default ~8K).
pub const DEFAULT_MAX_INPUT_TOKENS: usize = 8_192;
/// Map detail radius around the own units (§5.1).
pub const DEFAULT_MAP_WINDOW_RADIUS: i16 = 24;
/// Journal lines of the "recent events" section (§5.1).
pub const DEFAULT_MAX_EVENT_LINES: usize = 12;
/// Input tokens a single turn may spend (§5.3).
pub const DEFAULT_MAX_INPUT_TOKENS_PER_TURN: usize = 8_192;
/// Input tokens a whole match may spend (§5.3).
pub const DEFAULT_MAX_INPUT_TOKENS_MATCH: usize = 400_000;
/// LLM calls a whole match may spend (§5.3).
pub const DEFAULT_MAX_CALLS_PER_MATCH: u32 = 400;
/// Reasoning ("thinking") tokens one turn may spend (owner decision 2026-12-02).
///
/// The provider bills reasoning as output and reports it in
/// `usage.completion_tokens_details.reasoning_tokens`; the adapter counts it
/// separately from the prompt so a thinking model cannot silently eat the turn.
pub const DEFAULT_MAX_REASONING_TOKENS_PER_TURN: usize = 2_048;
/// Tool calls one reply may contribute (§4.4 order budget, LLM-sized).
pub const DEFAULT_MAX_TOOL_CALLS_PER_TURN: usize = 16;
/// Chat lines one turn may send (owner decision 2026-12-01, §4.4 item 4).
pub const DEFAULT_MAX_CHAT_PER_TURN: usize = 2;
/// Host polls a turn may wait for the LLM before the driver reports a timeout.
///
/// 480 polls ≈ 8 s at the 60 Hz frame of the local match; the turn window itself is
/// `DriverConfig::turn_timeout_polls` (600 ≈ 10 s), so the driver's own deadline fires
/// first and the fallback ladder replaces the turn with the port's own AI.
pub const DEFAULT_REQUEST_DEADLINE_POLLS: u32 = 480;

/// Why a settings document was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// The JSON text is not a settings document.
    Json(String),
    /// A slot name `("RED"…)` is not one of the four playable teams.
    UnknownSlot(String),
    /// The document parsed but is unusable (empty base URL, zero budget…).
    Invalid(String),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(message) => write!(formatter, "LLM settings JSON: {message}"),
            Self::UnknownSlot(name) => write!(formatter, "unknown team slot {name}"),
            Self::Invalid(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for ConfigError {}

/// Whether this build carries the opt-in HTTPS transport (cargo feature `tls`).
pub const fn tls_available() -> bool {
    cfg!(feature = "tls")
}

/// Depth of the provider's thinking mode (owner decision 2026-12-02).
///
/// Sent as the `reasoning_effort` request field only together with
/// `thinking: {"type": "enabled"}`; a slot that does not enable
/// [`ProviderConfig::show_reasoning`] sends neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReasoningEffort {
    /// Short, cheaper reasoning (`"low"`).
    #[default]
    Low,
    /// The provider's deep mode (`"high"`; DeepSeek's own default when it thinks).
    High,
}

impl ReasoningEffort {
    /// The wire value of `reasoning_effort`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::High => "high",
        }
    }
}

/// OpenAI-compatible endpoint and request parameters of one slot (§5.3, N11).
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProviderConfig {
    /// Base URL without the trailing `/chat/completions` (`…/v1`).
    pub base_url: String,
    /// Model name (`deepseek-chat`, `deepseek-reasoner`, any OpenAI-compatible id).
    pub model: String,
    /// Literal API key. Prefer [`Self::api_key_env`] so the key stays out of files.
    pub api_key: String,
    /// Environment variable that holds the key; wins over an empty [`Self::api_key`].
    pub api_key_env: Option<String>,
    /// Sampling temperature: 0 for a reproducible reply on a retry (§5.3).
    ///
    /// **Ignored in thinking mode.** When [`Self::show_reasoning`] is on, the request
    /// carries no `temperature` at all: the provider's thinking sampler ignores it
    /// (owner decision 2026-12-02), so sending it would only mislead a reader of the
    /// request log.
    pub temperature: f32,
    /// Enable the provider's thinking mode for this slot (owner decision 2026-12-02).
    ///
    /// `true` adds `thinking: {"type": "enabled"}` (plus `reasoning_effort`) to the
    /// request and captures `choices[0].message.reasoning_content` as **diagnostics**:
    /// it never becomes a `Command` (the commands still come from `tool_calls` alone).
    /// `false` (default) sends no thinking directive and ignores a trace the provider
    /// returns anyway (a reasoner model always answers with `reasoning_content`).
    pub show_reasoning: bool,
    /// Depth of the thinking mode, sent as `reasoning_effort` when
    /// [`Self::show_reasoning`] is on.
    pub reasoning_effort: ReasoningEffort,
    /// `max_tokens` of the reply.
    pub max_output_tokens: u32,
    /// Per-attempt HTTP timeout.
    pub request_timeout_ms: u64,
    /// Attempts per call (≥ 1).
    pub max_attempts: u32,
    /// First backoff between attempts.
    pub retry_backoff_ms: u64,
}

impl Default for ProviderConfig {
    fn default() -> Self {
        Self {
            base_url: DEFAULT_BASE_URL.to_string(),
            model: DEFAULT_MODEL.to_string(),
            api_key: String::new(),
            api_key_env: Some("DEEPSEEK_API_KEY".to_string()),
            temperature: 0.0,
            show_reasoning: false,
            reasoning_effort: ReasoningEffort::default(),
            max_output_tokens: DEFAULT_MAX_OUTPUT_TOKENS,
            request_timeout_ms: DEFAULT_REQUEST_TIMEOUT_MS,
            max_attempts: DEFAULT_MAX_ATTEMPTS,
            retry_backoff_ms: DEFAULT_RETRY_BACKOFF_MS,
        }
    }
}

// The key is a secret: it must not leak into a log line, a HUD string or a test failure
// message (§5.5). `Debug` therefore prints a marker instead of the value.
impl fmt::Debug for ProviderConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ProviderConfig")
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("api_key", &"<redacted>")
            .field("api_key_env", &self.api_key_env)
            .field("temperature", &self.temperature)
            .field("show_reasoning", &self.show_reasoning)
            .field("reasoning_effort", &self.reasoning_effort)
            .field("max_output_tokens", &self.max_output_tokens)
            .field("request_timeout_ms", &self.request_timeout_ms)
            .field("max_attempts", &self.max_attempts)
            .field("retry_backoff_ms", &self.retry_backoff_ms)
            .finish()
    }
}

impl ProviderConfig {
    /// The `chat/completions` URL (`base_url` without a trailing slash).
    pub fn endpoint(&self) -> String {
        format!("{}/chat/completions", self.base_url.trim_end_matches('/'))
    }

    /// The API key to send: the literal value, else the environment variable.
    ///
    /// `None` — the provider needs no key (a local proxy) or the variable is unset; the
    /// client then sends no `Authorization` header, which a local endpoint accepts and a
    /// hosted one refuses with 401 (an [`LlmStatus::Error`](crate::client::LlmStatus)).
    pub fn resolve_key(&self) -> Option<String> {
        if !self.api_key.is_empty() {
            return Some(self.api_key.clone());
        }

        self.api_key_env
            .as_ref()
            .and_then(|name| std::env::var(name).ok())
            .filter(|value| !value.is_empty())
    }

    /// The per-attempt timeout as a duration.
    pub fn timeout(&self) -> Duration {
        Duration::from_millis(self.request_timeout_ms.max(1))
    }

    /// Fewest attempts any call makes (the value is clamped, never zero).
    pub const fn attempts(&self) -> u32 {
        if self.max_attempts == 0 {
            1
        } else {
            self.max_attempts
        }
    }

    /// Whether two providers address the same endpoint and model — the prompt cache
    /// key of the adapter (N11: slots may differ, so this is per slot).
    pub fn same_endpoint(&self, other: &Self) -> bool {
        self.base_url == other.base_url && self.model == other.model
    }
}

/// Prompt shaping (§5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PromptSettings {
    /// Maximum estimated input tokens of one prompt.
    pub max_input_tokens: usize,
    /// Map detail radius around the own units, in cells.
    pub map_window_radius: i16,
    /// Smallest radius the budget trimming may shrink the window to.
    pub min_map_window_radius: i16,
    /// Journal lines in the "recent events" section.
    pub max_event_lines: usize,
}

impl Default for PromptSettings {
    fn default() -> Self {
        Self {
            max_input_tokens: DEFAULT_MAX_INPUT_TOKENS,
            map_window_radius: DEFAULT_MAP_WINDOW_RADIUS,
            min_map_window_radius: 0,
            max_event_lines: DEFAULT_MAX_EVENT_LINES,
        }
    }
}

/// Token/call budgets of §5.3 (per turn and per match).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TokenBudgetConfig {
    /// Input tokens one turn may spend.
    pub max_input_tokens_per_turn: usize,
    /// Input tokens the whole match may spend.
    pub max_input_tokens_match: usize,
    /// Calls the whole match may spend.
    pub max_calls_per_match: u32,
    /// Reasoning ("thinking") tokens one turn may spend (owner decision 2026-12-02).
    ///
    /// Reasoning is counted on its own, separately from the prompt: DeepSeek reports
    /// it in `usage.completion_tokens_details.reasoning_tokens`, and those tokens are
    /// already part of `completion_tokens` (the provider bills them as output). When
    /// a provider instead folds them into `usage.prompt_tokens`, the prompt budget
    /// still catches them; this limit catches the trace on its own. An overrun
    /// truncates the trace in the report/log and passes the turn **without a further
    /// request** (the §4.5 ladder). `0` means "no separate reasoning limit".
    pub max_reasoning_tokens_per_turn: usize,
}

impl Default for TokenBudgetConfig {
    fn default() -> Self {
        Self {
            max_input_tokens_per_turn: DEFAULT_MAX_INPUT_TOKENS_PER_TURN,
            max_input_tokens_match: DEFAULT_MAX_INPUT_TOKENS_MATCH,
            max_calls_per_match: DEFAULT_MAX_CALLS_PER_MATCH,
            max_reasoning_tokens_per_turn: DEFAULT_MAX_REASONING_TOKENS_PER_TURN,
        }
    }
}

/// How the adapter turns one turn into LLM work (§4.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LlmMode {
    /// Turn based: one batch per turn, then `EndTurn`.
    #[default]
    TurnBased,
    /// Simultaneous moves: a stream of batches inside the turn window.
    RealTime,
    /// The hybrid of §5.4: the LLM only plans at the turn boundary, a deterministic
    /// script executes the plan every poll.
    Hybrid,
}

/// Settings of one LLM-led slot — the document in `DriverConfig::settings`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LlmSettings {
    /// Provider, model and key of **this** slot (N11).
    pub provider: ProviderConfig,
    /// Prompt shaping (§5.1).
    pub prompt: PromptSettings,
    /// Token/call budgets (§5.3).
    pub budget: TokenBudgetConfig,
    /// Turn shape (§4.3).
    pub mode: LlmMode,
    /// Tool calls one reply may contribute.
    pub max_tool_calls_per_turn: usize,
    /// Chat lines one turn may send.
    pub max_chat_per_turn: usize,
    /// Host polls the adapter waits for the reply before it reports a timeout.
    pub request_deadline_polls: u32,
    /// Chatty system line (the owner allowed the LLM to talk, §9.0 item 3).
    pub allow_chat: bool,
}

impl Default for LlmSettings {
    fn default() -> Self {
        Self {
            provider: ProviderConfig::default(),
            prompt: PromptSettings::default(),
            budget: TokenBudgetConfig::default(),
            mode: LlmMode::default(),
            max_tool_calls_per_turn: DEFAULT_MAX_TOOL_CALLS_PER_TURN,
            max_chat_per_turn: DEFAULT_MAX_CHAT_PER_TURN,
            request_deadline_polls: DEFAULT_REQUEST_DEADLINE_POLLS,
            allow_chat: true,
        }
    }
}

impl LlmSettings {
    /// Parses the settings JSON (an empty string is the default document).
    pub fn from_json(text: &str) -> Result<Self, ConfigError> {
        if text.trim().is_empty() {
            return Ok(Self::default());
        }

        let settings: Self =
            serde_json::from_str(text).map_err(|error| ConfigError::Json(error.to_string()))?;

        settings.validate()?;

        Ok(settings)
    }

    /// Parses the settings the host put into [`DriverConfig::settings`] (§4.1: opaque to
    /// the host, owned by the adapter).
    pub fn from_driver_config(config: &DriverConfig) -> Result<Self, ConfigError> {
        Self::from_json(&config.settings)
    }

    /// Checks what the defaults cannot promise: a usable endpoint and non-zero budgets.
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.provider.base_url.trim().is_empty() {
            return Err(ConfigError::Invalid(
                "provider.base_url is empty: the OpenAI-compatible endpoint is required"
                    .to_string(),
            ));
        }

        if !self.provider.base_url.starts_with("http://")
            && !self.provider.base_url.starts_with("https://")
        {
            return Err(ConfigError::Invalid(format!(
                "provider.base_url must start with http:// or https://, got {}",
                self.provider.base_url
            )));
        }

        if self.provider.model.trim().is_empty() {
            return Err(ConfigError::Invalid(
                "provider.model is empty: the model is part of the slot configuration (N11)"
                    .to_string(),
            ));
        }

        if self.prompt.max_input_tokens == 0 {
            return Err(ConfigError::Invalid(
                "prompt.max_input_tokens must be > 0".to_string(),
            ));
        }

        Ok(())
    }

    /// The settings as the JSON text a host puts into `DriverConfig::settings`.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("the LLM settings are serializable")
    }

    /// `true` when the provider endpoint needs the opt-in TLS transport or an injected
    /// one (the built-in transport is plaintext HTTP/1.1).
    pub fn requires_tls(&self) -> bool {
        self.provider.base_url.starts_with("https://")
    }
}

/// The match-level provider document: a default plus per-slot overrides (N11).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SlotProviders {
    /// Provider used by every slot without an override.
    pub default: LlmSettings,
    /// Overrides keyed by slot name (`"RED"`, `"GREEN"`, `"BLUE"`, `"YELLOW"`).
    pub slots: BTreeMap<String, LlmSettings>,
}

impl SlotProviders {
    /// Parses the match-level document (an empty string is "every slot plays the
    /// default provider").
    pub fn from_json(text: &str) -> Result<Self, ConfigError> {
        if text.trim().is_empty() {
            return Ok(Self::default());
        }

        let document: Self =
            serde_json::from_str(text).map_err(|error| ConfigError::Json(error.to_string()))?;

        document.validate()?;

        Ok(document)
    }

    /// Checks the default provider and every per-slot override.
    ///
    /// Split out of [`Self::from_json`] so a host that deserializes the document as
    /// part of a larger file (the client's `settings.jsonc`) can run the same checks.
    pub fn validate(&self) -> Result<(), ConfigError> {
        self.default.validate()?;

        for (name, settings) in &self.slots {
            if slot_by_name(name).is_none() {
                return Err(ConfigError::UnknownSlot(name.clone()));
            }

            settings.validate()?;
        }

        Ok(())
    }

    /// The distinct models this document offers, in a stable order: the default
    /// model first, then the per-slot overrides in slot-name order (N11).
    ///
    /// This is the list the setup screen cycles through after the scripted plugin:
    /// the models are part of the host configuration, not of the adapter.
    pub fn models(&self) -> Vec<String> {
        let mut models = Vec::new();
        let mut push = |model: &str| {
            if !model.trim().is_empty() && !models.iter().any(|known: &String| known == model) {
                models.push(model.to_string());
            }
        };

        push(&self.default.provider.model);

        for settings in self.slots.values() {
            push(&settings.provider.model);
        }

        models
    }

    /// Settings of `model` for `slot` (N11): the slot's own override when it names
    /// that model, else the document default, else the first override that does.
    pub fn settings_for_model_in_slot(&self, model: &str, slot: TeamId) -> Option<LlmSettings> {
        if let Some(settings) = slot_name(slot).and_then(|name| self.slots.get(name)) {
            if settings.provider.model == model {
                return Some(settings.clone());
            }
        }

        if self.default.provider.model == model {
            return Some(self.default.clone());
        }

        self.slots
            .values()
            .find(|settings| settings.provider.model == model)
            .cloned()
    }

    /// The settings of `slot`: its override, else the document default.
    pub fn for_slot(&self, slot: TeamId) -> LlmSettings {
        slot_name(slot)
            .and_then(|name| self.slots.get(name))
            .cloned()
            .unwrap_or_else(|| self.default.clone())
    }

    /// The model `slot` plays (N10: the model of every team goes into the replay header).
    pub fn model_for(&self, slot: TeamId) -> String {
        self.for_slot(slot).provider.model
    }

    /// The `DriverConfig::settings` JSON of `slot` — what the host passes to the driver.
    pub fn settings_json_for(&self, slot: TeamId) -> Result<String, ConfigError> {
        let settings = self.for_slot(slot);

        settings.validate()?;

        Ok(settings.to_json())
    }
}

/// Display name of a playable slot, `None` for the alien/empty ids.
pub fn slot_name(slot: TeamId) -> Option<&'static str> {
    match slot.0 {
        0 => Some("RED"),
        1 => Some("GREEN"),
        2 => Some("BLUE"),
        3 => Some("YELLOW"),
        _ => None,
    }
}

/// The slot of a display name (case-sensitive, the names [`slot_name`] returns).
pub fn slot_by_name(name: &str) -> Option<TeamId> {
    match name {
        "RED" => Some(TeamId(0)),
        "GREEN" => Some(TeamId(1)),
        "BLUE" => Some(TeamId(2)),
        "YELLOW" => Some(TeamId(3)),
        _ => None,
    }
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
