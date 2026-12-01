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

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use crate::config::{ProviderConfig, TokenBudgetConfig};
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
    /// `usage.completion_tokens`.
    pub completion_tokens: u32,
    /// `usage.total_tokens`.
    pub total_tokens: u32,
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
    pub temperature: f32,
    /// `max_tokens` of the reply.
    pub max_tokens: u32,
    /// Send the adapter's tool schema.
    pub tools: bool,
}

impl ChatRequest {
    /// A tool-call request for one observation texture.
    pub fn tool_calls(messages: Vec<Message>, temperature: f32, max_tokens: u32) -> Self {
        Self {
            messages,
            temperature,
            max_tokens,
            tools: true,
        }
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

impl ChatClient {
    /// A client for `provider` over `transport`.
    pub fn new(provider: ProviderConfig, transport: Arc<dyn HttpTransport>) -> Self {
        Self {
            provider,
            transport,
            budget: TokenBudgetConfig::default(),
            state: BudgetState::default(),
            stats: ClientStats::default(),
        }
    }

    /// The client with explicit token/call budgets.
    pub fn with_budget(mut self, budget: TokenBudgetConfig) -> Self {
        self.budget = budget;

        self
    }

    /// The provider this client speaks to.
    pub const fn provider(&self) -> &ProviderConfig {
        &self.provider
    }

    /// The model of this slot — it goes into the replay header (N10).
    pub fn model(&self) -> &str {
        &self.provider.model
    }

    /// The counters.
    pub const fn stats(&self) -> ClientStats {
        self.stats
    }

    /// What the slot spent.
    pub const fn budget_state(&self) -> BudgetState {
        self.state
    }

    /// Starts a new turn: the per-turn token budget is replenished.
    pub fn begin_turn(&mut self) {
        self.state.turn_input_tokens = 0;
    }

    /// Whether the match budget allows one more call of `estimated_input_tokens`.
    pub fn can_spend(&self, estimated_input_tokens: usize) -> bool {
        if self.state.calls >= self.budget.max_calls_per_match {
            return false;
        }

        if estimated_input_tokens > self.budget.max_input_tokens_per_turn {
            return false;
        }

        if self
            .state
            .turn_input_tokens
            .saturating_add(estimated_input_tokens)
            > self.budget.max_input_tokens_per_turn
        {
            return false;
        }

        self.state
            .match_input_tokens
            .saturating_add(estimated_input_tokens)
            <= self.budget.max_input_tokens_match
    }

    /// One `chat/completions` call, with the retry policy of §5.3.
    ///
    /// `estimated_input_tokens` is the local estimate of the prompt the caller builds
    /// from [`crate::prompt::estimate_tokens`]; it is what the budget is enforced
    /// against. The call is refused (no request) with [`LlmStatus::BudgetExhausted`]
    /// when the turn or the match budget is spent.
    pub fn complete(
        &mut self,
        request: &ChatRequest,
        estimated_input_tokens: usize,
    ) -> ChatOutcome {
        if !self.can_spend(estimated_input_tokens) {
            return ChatOutcome::refused(
                LlmStatus::BudgetExhausted,
                format!(
                    "token/call budget: turn {} + {} > {}, match {} > {}, calls {} >= {}",
                    self.state.turn_input_tokens,
                    estimated_input_tokens,
                    self.budget.max_input_tokens_per_turn,
                    self.state.match_input_tokens,
                    self.budget.max_input_tokens_match,
                    self.state.calls,
                    self.budget.max_calls_per_match,
                ),
            );
        }

        let policy = RetryPolicy::of(&self.provider);
        let http_request = self.build_request(request);
        let mut attempt = 1u32;

        loop {
            self.stats.requests = self.stats.requests.saturating_add(1);
            let outcome = self.attempt(&http_request, attempt);

            // The call consumed budget even when it failed: a provider refuses a bad
            // request after charging it, and an honest budget must assume it did.
            self.state.calls = self.state.calls.saturating_add(1);
            self.state.match_input_tokens = self
                .state
                .match_input_tokens
                .saturating_add(estimated_input_tokens);
            self.state.turn_input_tokens = self
                .state
                .turn_input_tokens
                .saturating_add(estimated_input_tokens);
            self.stats.estimated_input_tokens = self
                .stats
                .estimated_input_tokens
                .saturating_add(estimated_input_tokens as u64);

            match outcome {
                Ok(success) => {
                    self.stats.reported_input_tokens = self
                        .stats
                        .reported_input_tokens
                        .saturating_add(u64::from(success.usage.prompt_tokens));
                    self.stats.reported_output_tokens = self
                        .stats
                        .reported_output_tokens
                        .saturating_add(u64::from(success.usage.completion_tokens));

                    return ChatOutcome {
                        status: LlmStatus::Ok,
                        tool_calls: success.tool_calls,
                        content: success.content,
                        usage: success.usage,
                        attempts: attempt,
                        detail: String::new(),
                    };
                }
                Err(failure) => {
                    let retryable = failure.retryable && attempt < policy.max_attempts;

                    if retryable {
                        self.stats.retries = self.stats.retries.saturating_add(1);
                        std::thread::sleep(policy.backoff_for(attempt));
                        attempt += 1;

                        continue;
                    }

                    self.stats.failures = self.stats.failures.saturating_add(1);

                    return ChatOutcome {
                        status: failure.status,
                        tool_calls: Vec::new(),
                        content: None,
                        usage: Usage::default(),
                        attempts: attempt,
                        detail: failure.detail,
                    };
                }
            }
        }
    }

    /// The wire request of one attempt.
    fn build_request(&self, request: &ChatRequest) -> HttpRequest {
        let mut body = json!({
            "model": self.provider.model,
            "messages": request.messages.iter().map(Message::to_json).collect::<Vec<_>>(),
            "temperature": request.temperature,
            "max_tokens": request.max_tokens,
            "stream": false,
        });

        if request.tools {
            body["tools"] = Value::Array(openai_tools());
            body["tool_choice"] = json!("auto");
        }

        let mut headers = vec![("Accept".to_string(), "application/json".to_string())];

        if let Some(key) = self.provider.resolve_key() {
            headers.push(("Authorization".to_string(), format!("Bearer {key}")));
        }

        HttpRequest {
            url: self.provider.endpoint(),
            headers,
            body: body.to_string(),
            timeout: self.provider.timeout(),
        }
    }

    /// One attempt: send, read, classify.
    fn attempt(&self, request: &HttpRequest, _attempt: u32) -> Result<ParsedCompletion, Failure> {
        let response = self
            .transport
            .post_json(request)
            .map_err(|error| match error {
                TransportError::Timeout => Failure {
                    status: LlmStatus::Timeout,
                    retryable: true,
                    detail: error.to_string(),
                },
                TransportError::Io(message) => Failure {
                    status: LlmStatus::Error,
                    retryable: true,
                    detail: format!("transport: {message}"),
                },
                TransportError::Protocol(message) => Failure {
                    status: LlmStatus::MalformedResponse,
                    retryable: true,
                    detail: format!("transport: {message}"),
                },
                TransportError::UnsupportedScheme(message) => Failure {
                    status: LlmStatus::Error,
                    retryable: false,
                    detail: message,
                },
            })?;

        match response.status {
            200..=299 => {
                // A provider may answer `200` with an `{"error": …}` document (a proxy
                // in front of the model does it): that is an API error the retry cannot
                // fix, not a malformed protocol.
                if let Some(error) = provider_error(&response.body) {
                    return Err(Failure {
                        status: LlmStatus::Error,
                        retryable: false,
                        detail: error,
                    });
                }

                parse_completion(&response.body).map_err(|detail| Failure {
                    status: LlmStatus::MalformedResponse,
                    retryable: true,
                    detail,
                })
            }
            408 => Err(Failure {
                status: LlmStatus::Timeout,
                retryable: true,
                detail: "HTTP 408".to_string(),
            }),
            429 => Err(Failure {
                status: LlmStatus::RateLimited,
                retryable: true,
                detail: "HTTP 429".to_string(),
            }),
            500..=599 => Err(Failure {
                status: LlmStatus::Error,
                retryable: true,
                detail: format!("HTTP {}: {}", response.status, snippet(&response.body)),
            }),
            401 | 403 => Err(Failure {
                status: LlmStatus::Error,
                retryable: false,
                detail: format!("HTTP {}: authentication refused", response.status),
            }),
            other => Err(Failure {
                status: LlmStatus::Error,
                retryable: false,
                detail: format!("HTTP {other}: {}", snippet(&response.body)),
            }),
        }
    }
}

/// One failed attempt.
struct Failure {
    status: LlmStatus,
    retryable: bool,
    detail: String,
}

/// A parsed successful reply.
#[derive(Debug, Clone, PartialEq)]
struct ParsedCompletion {
    tool_calls: Vec<ToolCall>,
    content: Option<String>,
    usage: Usage,
}

/// Parses `choices[0].message` of an OpenAI-compatible completion.
fn parse_completion(body: &str) -> Result<ParsedCompletion, String> {
    let value: Value =
        serde_json::from_str(body).map_err(|error| format!("the reply is not JSON: {error}"))?;

    if let Some(error) = value.get("error") {
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("provider error");

        return Err(format!("provider error: {message}"));
    }

    let choices = value
        .get("choices")
        .and_then(Value::as_array)
        .ok_or_else(|| "the reply has no choices".to_string())?;
    let choice = choices
        .first()
        .ok_or_else(|| "the reply has an empty choices array".to_string())?;
    let message = choice
        .get("message")
        .ok_or_else(|| "the choice has no message".to_string())?;

    let mut tool_calls = Vec::new();

    if let Some(calls) = message.get("tool_calls").and_then(Value::as_array) {
        for (index, call) in calls.iter().enumerate() {
            let function = call
                .get("function")
                .ok_or_else(|| format!("tool call {index} has no function"))?;
            let name = function
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("tool call {index} has no function name"))?;
            let arguments = match function.get("arguments") {
                Some(Value::String(text)) => text.clone(),
                Some(other) => other.to_string(),
                None => "{}".to_string(),
            };
            let id = call
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| format!("call_{index}"));

            tool_calls.push(ToolCall {
                id,
                name: name.to_string(),
                arguments,
            });
        }
    }

    let content = message
        .get("content")
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .map(str::to_string);

    let usage = Usage {
        prompt_tokens: usage_field(&value, "prompt_tokens"),
        completion_tokens: usage_field(&value, "completion_tokens"),
        total_tokens: usage_field(&value, "total_tokens"),
    };

    Ok(ParsedCompletion {
        tool_calls,
        content,
        usage,
    })
}

fn usage_field(value: &Value, field: &str) -> u32 {
    value
        .get("usage")
        .and_then(|usage| usage.get(field))
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
        .unwrap_or(0)
}

/// The `{"error": {"message": …}}` document a provider may answer with, if any.
fn provider_error(body: &str) -> Option<String> {
    let value: Value = serde_json::from_str(body).ok()?;
    let error = value.get("error")?;
    let message = error
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("the provider reported an error");

    Some(format!("provider error: {message}"))
}

/// A bounded, control-free excerpt of a provider error body (logs).
fn snippet(body: &str) -> String {
    let text: String = body
        .chars()
        .filter(|character| !character.is_control())
        .take(160)
        .collect();

    text.trim().to_string()
}

#[cfg(test)]
#[path = "client_tests.rs"]
mod tests;
