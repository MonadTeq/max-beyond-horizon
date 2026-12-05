//! The OpenAI-compatible client: one `chat/completions` call with tool calls (§5.3).
//!
//! The wire contract is the OpenAI `chat/completions` one, which the owner fixed as the
//! provider interface (§9.0 item 4): `POST {base_url}/chat/completions` with
//! `{model, messages, tools, tool_choice, temperature, max_tokens}` and the reply read
//! from `choices[0].message.tool_calls` (`function.name` + JSON-string `function.arguments`).
//! DeepSeek is the first provider; any endpoint that speaks the same protocol works
//! without a code change, and the endpoint/model/key are per slot (N11).
//!
//! # Failure is a value, not a panic
//!
//! Every outcome is a [`ChatOutcome`] with an [`LlmStatus`]; the fallback ladder of §4.5
//! is driven by exactly three of them — [`LlmStatus::Timeout`],
//! [`LlmStatus::RateLimited`] and [`LlmStatus::Error`] — plus
//! [`LlmStatus::BudgetExhausted`] (the §5.3 token/call budget) and
//! [`LlmStatus::MalformedResponse`] (the reply was not the protocol).
//!
//! Retries follow §5.3: a small bounded backoff inside the turn window. Timeouts,
//! `429`, `5xx`, a dropped connection and an unparsable body are retried; an
//! authentication error (`401`/`403`) and an unsupported URL scheme are not (a retry
//! cannot fix a configuration).
//!
//! # Cost
//!
//! The client accounts both numbers: the local prompt estimate (what the budget is
//! enforced against, [`crate::prompt::estimate_tokens`]) and the provider's `usage`
//! report (what the match actually cost). [`ChatClient::stats`] exposes them — the
//! "стоимость, токены/ход" gate of §7 reads those counters.
//!
//! # Reasoning (owner decision 2026-12-02)
//!
//! A [`ChatRequest`] with [`ChatRequest::thinking`] set adds
//! `thinking: {"type": "enabled"}` and `reasoning_effort` to the body, and the reply's
//! `choices[0].message.reasoning_content` is parsed into
//! [`ChatOutcome::reasoning`] — **diagnostics, never a command**. Reasoning tokens are
//! counted apart from the prompt (`usage.completion_tokens_details.reasoning_tokens`,
//! already included in `completion_tokens`) and the trace is truncated to the slot's
//! reasoning budget; an overrun is reported as
//! [`ChatOutcome::reasoning_over_budget`], so the driver passes the turn instead of
//! spending a further request.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use crate::config::{ProviderConfig, ReasoningEffort, TokenBudgetConfig};
use crate::http::{HttpRequest, HttpTransport, TransportError};
use crate::tools::openai_tools;

/// One chat message of the request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// `system` / `user` / `assistant`.
    pub role: String,
    /// Text content.
    pub content: String,
}

impl Message {
    /// A system instruction (§5.5: the data-is-untrusted guard lives here).
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: "system".to_string(),
            content: content.into(),
        }
    }

    /// A user message (the observation texture of §5.1).
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".to_string(),
            content: content.into(),
        }
    }

    /// An assistant message (the adapter's own earlier reply).
    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: "assistant".to_string(),
            content: content.into(),
        }
    }

    fn to_json(&self) -> Value {
        json!({"role": self.role, "content": self.content})
    }
}

/// One tool call of the reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCall {
    /// Provider call id (`call_…`), kept for diagnostics.
    pub id: String,
    /// Tool name.
    pub name: String,
    /// Arguments as the provider sent them (a JSON string, per the protocol).
    pub arguments: String,
}

/// Token usage the provider reported (zeros when the provider omits it).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    /// `usage.prompt_tokens`.
    pub prompt_tokens: u32,
    /// `usage.completion_tokens` (already includes the reasoning tokens below).
    pub completion_tokens: u32,
    /// `usage.total_tokens`.
    pub total_tokens: u32,
    /// Reasoning ("thinking") tokens, from `usage.completion_tokens_details.reasoning_tokens`
    /// (or a local estimate when the provider omits the detail but sent a trace).
    ///
    /// They are **included in [`Self::completion_tokens`]**: the provider bills them
    /// as output. The adapter still counts them separately, because the reasoning
    /// budget of one turn ([`TokenBudgetConfig::max_reasoning_tokens_per_turn`]) is a
    /// budget of its own.
    pub reasoning_tokens: u32,
}

/// What happened to one LLM call — the value the fallback ladder reads (§4.5, §5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LlmStatus {
    /// A protocol-valid reply (with or without tool calls).
    Ok,
    /// No reply inside the request budget (or a `408`).
    Timeout,
    /// HTTP `429` after the retries.
    RateLimited,
    /// Any other transport/API error (`5xx`, `401`, a dead socket, a protocol error).
    Error,
    /// The body is not an OpenAI completion (bad JSON, no `choices`, no `message`).
    MalformedResponse,
    /// The §5.3 token/call budget of the slot is spent.
    BudgetExhausted,
}

impl LlmStatus {
    /// `true` for [`Self::Ok`].
    pub const fn is_ok(self) -> bool {
        matches!(self, Self::Ok)
    }

    /// Whether the status asks the host for the fallback ladder (§4.5).
    pub const fn triggers_fallback(self) -> bool {
        matches!(
            self,
            Self::Timeout | Self::RateLimited | Self::Error | Self::BudgetExhausted
        )
    }

    /// Log/HUD wording.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Timeout => "timeout",
            Self::RateLimited => "rate limited",
            Self::Error => "error",
            Self::MalformedResponse => "malformed response",
            Self::BudgetExhausted => "budget exhausted",
        }
    }
}

/// One request of the client.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatRequest {
    /// Conversation (system instruction + observation).
    pub messages: Vec<Message>,
    /// Temperature (0 for a reproducible retry, §5.3).
    ///
    /// Not sent when [`Self::thinking`] is set: the provider ignores the sampler in
    /// thinking mode (owner decision 2026-12-02), and a request log must not suggest
    /// otherwise.
    pub temperature: f32,
    /// `max_tokens` of the reply.
    pub max_tokens: u32,
    /// Send the adapter's tool schema.
    pub tools: bool,
    /// Thinking mode at this depth: adds `thinking: {"type": "enabled"}` and
    /// `reasoning_effort` to the body and keeps the reply's `reasoning_content`.
    ///
    /// `None` — a plain request: no thinking directive, and a `reasoning_content` the
    /// provider returns anyway is ignored.
    pub thinking: Option<ReasoningEffort>,
}

impl ChatRequest {
    /// A tool-call request for one observation texture.
    pub fn tool_calls(messages: Vec<Message>, temperature: f32, max_tokens: u32) -> Self {
        Self {
            messages,
            temperature,
            max_tokens,
            tools: true,
            thinking: None,
        }
    }

    /// The same request with the thinking mode enabled at `effort` (owner decision
    /// 2026-12-02). The provider's thinking sampler ignores `temperature`, so the
    /// field is not sent for this request.
    pub fn with_thinking(mut self, effort: ReasoningEffort) -> Self {
        self.thinking = Some(effort);

        self
    }
}

/// Retry policy derived from the provider configuration (§5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    /// Attempts including the first.
    pub max_attempts: u32,
    /// First backoff.
    pub backoff: Duration,
    /// Upper bound of one backoff.
    pub max_backoff: Duration,
}

impl RetryPolicy {
    /// The policy of a provider: `max_attempts`, `retry_backoff_ms`, capped by the
    /// request timeout.
    pub fn of(provider: &ProviderConfig) -> Self {
        let backoff = Duration::from_millis(provider.retry_backoff_ms);
        let max_backoff = provider.timeout().max(backoff);

        Self {
            max_attempts: provider.attempts(),
            backoff,
            max_backoff,
        }
    }

    /// The backoff before attempt `attempt` (1-based): exponential, capped.
    pub fn backoff_for(&self, attempt: u32) -> Duration {
        let factor = 1u32 << attempt.saturating_sub(1).min(10);

        (self.backoff * factor).min(self.max_backoff)
    }
}

/// The outcome of one `complete` call.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatOutcome {
    /// What happened.
    pub status: LlmStatus,
    /// Tool calls of a successful reply, in the provider's order.
    pub tool_calls: Vec<ToolCall>,
    /// Plain assistant text (the chat of §9.0 item 3 may ride it).
    pub content: Option<String>,
    /// `choices[0].message.reasoning_content` — **diagnostics**, never a command.
    ///
    /// `None` unless the request enabled the thinking mode; already truncated to the
    /// reasoning limit of the slot ([`truncate_reasoning`]).
    pub reasoning: Option<String>,
    /// Whether [`Self::reasoning`] was cut to fit the limit.
    pub reasoning_truncated: bool,
    /// Whether the turn's reasoning budget was overrun: the trace is truncated and the
    /// driver passes the turn without issuing the batch.
    pub reasoning_over_budget: bool,
    /// Provider-reported usage.
    pub usage: Usage,
    /// Attempts spent (0 when the budget refused the call).
    pub attempts: u32,
    /// Diagnostic detail (status code, transport error, parse error) — never the key.
    pub detail: String,
}

impl ChatOutcome {
    /// A refusal that never reached the wire (budget).
    fn refused(status: LlmStatus, detail: impl Into<String>) -> Self {
        Self {
            status,
            tool_calls: Vec::new(),
            content: None,
            reasoning: None,
            reasoning_truncated: false,
            reasoning_over_budget: false,
            usage: Usage::default(),
            attempts: 0,
            detail: detail.into(),
        }
    }

    /// `true` when the host may use the calls.
    pub fn is_ok(&self) -> bool {
        self.status.is_ok()
    }
}

/// Counters of one client — the cost report of §5.3/§7.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ClientStats {
    /// Requests that reached the transport.
    pub requests: u32,
    /// Retries spent (a request repeated because of a retryable failure).
    pub retries: u32,
    /// Calls that ended in a non-`Ok` status.
    pub failures: u32,
    /// Estimated prompt tokens the client accounted (its local estimate).
    pub estimated_input_tokens: u64,
    /// `usage.prompt_tokens` the provider reported.
    pub reported_input_tokens: u64,
    /// `usage.completion_tokens` the provider reported.
    pub reported_output_tokens: u64,
    /// `usage.completion_tokens_details.reasoning_tokens` the provider reported.
    pub reported_reasoning_tokens: u64,
}

/// What the slot has spent so far (§5.3 budgets).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BudgetState {
    /// Estimated input tokens spent in the current turn.
    pub turn_input_tokens: usize,
    /// Estimated input tokens spent in the match.
    pub match_input_tokens: usize,
    /// Calls spent in the match.
    pub calls: u32,
    /// Reasoning tokens spent in the current turn (counted apart from the prompt).
    pub turn_reasoning_tokens: usize,
}

/// The OpenAI-compatible client of one slot.
pub struct ChatClient {
    provider: ProviderConfig,
    transport: Arc<dyn HttpTransport>,
    budget: TokenBudgetConfig,
    state: BudgetState,
    stats: ClientStats,
}

impl std::fmt::Debug for ChatClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ChatClient")
            .field("provider", &self.provider)
            .field("budget", &self.budget)
            .field("state", &self.state)
            .field("stats", &self.stats)
            .finish()
    }
}

/// Characters per token used to size the reasoning trace for the report/log.
pub const REASONING_CHARS_PER_TOKEN: usize = 4;
/// Hard cap of a reasoning trace when the slot sets no separate reasoning limit.
pub const MAX_REASONING_CHARS: usize = 8_192;

/// Truncates a reasoning trace to the slot's reasoning budget.
///
/// The trace is a diagnostic string, never sent back to the provider, so its size is
/// bounded by characters (4 per token, the estimate the adapter uses everywhere) and
/// not by a tokenizer. `max_tokens == 0` means "no separate limit": the hard cap
/// [`MAX_REASONING_CHARS`] applies. Returns the text and whether it was cut.
pub fn truncate_reasoning(trace: &str, max_tokens: usize) -> (String, bool) {
    let max_chars = if max_tokens == 0 {
        MAX_REASONING_CHARS
    } else {
        max_tokens
            .saturating_mul(REASONING_CHARS_PER_TOKEN)
            .min(MAX_REASONING_CHARS)
    };

    if trace.chars().count() <= max_chars {
        return (trace.to_string(), false);
    }

    let mut truncated: String = trace.chars().take(max_chars.saturating_sub(1)).collect();

    truncated.push('…');

    (truncated, true)
}

// The `client` body is split by concern into private child modules (HR-2.2);
// their items are re-exported below, so the `crate::client::*` paths are unchanged.
mod chat;
mod parse;

#[cfg(test)]
#[path = "client_tests.rs"]
mod tests;
