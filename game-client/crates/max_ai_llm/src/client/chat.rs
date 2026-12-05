//! The `ChatClient` call loop: budgets, retries and reply classification.
//!
//! Split from `client` under HR-2.2; behaviour-neutral.

use super::parse::{parse_completion, provider_error, snippet, ParsedCompletion};
use super::*;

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

    /// Starts a new turn: the per-turn token budgets are replenished.
    pub fn begin_turn(&mut self) {
        self.state.turn_input_tokens = 0;
        self.state.turn_reasoning_tokens = 0;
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

        // The reasoning budget of the turn is spent: the next call would only buy
        // more thinking the slot does not allow, so the driver gets a Pass instead of
        // a request (§5.3 "исчерпание → Pass/фолбэк").
        if self.budget.max_reasoning_tokens_per_turn > 0
            && self.state.turn_reasoning_tokens >= self.budget.max_reasoning_tokens_per_turn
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
                    "token/call budget: turn {} + {} > {}, match {} > {}, calls {} >= {}, \
                     reasoning {} >= {}",
                    self.state.turn_input_tokens,
                    estimated_input_tokens,
                    self.budget.max_input_tokens_per_turn,
                    self.state.match_input_tokens,
                    self.budget.max_input_tokens_match,
                    self.state.calls,
                    self.budget.max_calls_per_match,
                    self.state.turn_reasoning_tokens,
                    self.budget.max_reasoning_tokens_per_turn,
                ),
            );
        }

        let policy = RetryPolicy::of(&self.provider);
        let http_request = self.build_request(request);
        let thinking = request.thinking;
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
                Ok(mut success) => {
                    self.stats.reported_input_tokens = self
                        .stats
                        .reported_input_tokens
                        .saturating_add(u64::from(success.usage.prompt_tokens));
                    self.stats.reported_output_tokens = self
                        .stats
                        .reported_output_tokens
                        .saturating_add(u64::from(success.usage.completion_tokens));
                    self.stats.reported_reasoning_tokens = self
                        .stats
                        .reported_reasoning_tokens
                        .saturating_add(u64::from(success.usage.reasoning_tokens));

                    // A slot that did not ask for reasoning must not surface a trace a
                    // reasoner model sends anyway (owner decision 2026-12-02); the
                    // tokens still count in `usage`, because they were billed.
                    if thinking.is_none() {
                        success.reasoning = None;
                    }

                    let limit = self.budget.max_reasoning_tokens_per_turn;
                    let reasoning_tokens = success.usage.reasoning_tokens as usize;
                    // The reasoning budget governs the thinking mode only: a slot that
                    // spends on a reasoner without asking for reasoning is limited by
                    // the ordinary output budget, not by a trace it never sees.
                    let over_budget = thinking.is_some()
                        && limit > 0
                        && self
                            .state
                            .turn_reasoning_tokens
                            .saturating_add(reasoning_tokens)
                            > limit;
                    let (reasoning, reasoning_truncated) = match success.reasoning.take() {
                        Some(trace) => {
                            let (trace, truncated) = truncate_reasoning(&trace, limit);

                            (Some(trace), truncated)
                        }
                        None => (None, false),
                    };

                    if thinking.is_some() {
                        self.state.turn_reasoning_tokens = self
                            .state
                            .turn_reasoning_tokens
                            .saturating_add(reasoning_tokens);
                    }

                    return ChatOutcome {
                        status: LlmStatus::Ok,
                        tool_calls: success.tool_calls,
                        content: success.content,
                        reasoning,
                        reasoning_truncated,
                        reasoning_over_budget: over_budget,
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
                        reasoning: None,
                        reasoning_truncated: false,
                        reasoning_over_budget: false,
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
            "max_tokens": request.max_tokens,
            "stream": false,
        });

        // Thinking mode ignores the sampler (owner decision 2026-12-02): the request
        // carries the thinking directive and the effort instead of a temperature that
        // would have no effect. Enabling `show_reasoning` on the slot is what declares
        // that the configured provider speaks this extension, so the two fields always
        // travel together.
        match request.thinking {
            Some(effort) => {
                body["thinking"] = json!({"type": "enabled"});
                body["reasoning_effort"] = json!(effort.as_str());
            }
            None => {
                body["temperature"] = json!(request.temperature);
            }
        }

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
