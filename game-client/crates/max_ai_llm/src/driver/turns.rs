//! Turn jobs, prompt compilation, outcomes and the deadline.
//!
//! Split from `driver` under HR-2.2; behaviour-neutral.

use super::*;

impl LlmDriver {
    /// Builds the prompt of `view` and starts one job.
    pub(super) fn start_job(&mut self, begin_turn: bool) {
        let Some(prompt) = self.last_prompt.as_ref() else {
            return;
        };

        if !prompt.is_sendable() {
            self.stats.passes = self.stats.passes.saturating_add(1);
            self.signal = Some(DriverSignal::Pass);

            return;
        }

        let estimated = prompt.stats.estimated_tokens;

        if estimated > self.settings.budget.max_input_tokens_per_turn {
            self.stats.passes = self.stats.passes.saturating_add(1);
            self.signal = Some(DriverSignal::Pass);

            return;
        }

        let Some(jobs) = self.jobs.as_ref() else {
            return;
        };

        let job = Job {
            turn_token: self.turn_token,
            prompt: prompt.texture.clone(),
            estimated_tokens: estimated,
            begin_turn,
            temperature: self.settings.provider.temperature,
            max_tokens: self.settings.provider.max_output_tokens,
            thinking: self
                .settings
                .provider
                .show_reasoning
                .then_some(self.settings.provider.reasoning_effort),
        };

        match jobs.try_send(job) {
            Ok(()) => {
                self.waiting = Some(self.turn_token);
                self.polls_waiting = 0;
                self.stats.jobs = self.stats.jobs.saturating_add(1);
                self.status = DriverStatus::Working;
            }
            Err(_) => {
                // One job in flight is the contract; a full queue means the worker is
                // wedged, which the turn deadline turns into a fallback.
                self.status = DriverStatus::Working;
            }
        }
    }

    /// Compacts the current observation into `last_prompt`.
    pub(super) fn compile_prompt(&mut self, view: &PlayerView) {
        let events: Vec<AiVisibleEvent> = self.journal.iter().cloned().collect();
        let prompt = self.compactor.compact(view, &events);

        self.stats.last_prompt_tokens = prompt.stats.estimated_tokens;
        self.last_prompt = Some(prompt);
    }

    /// Derives the events of this observation into the journal (§4.6.3).
    pub(super) fn observe_events(&mut self, view: &PlayerView) {
        self.seq = self.seq.saturating_add(1);

        let Some(stream) = self.stream.as_mut() else {
            return;
        };

        let events = stream.observe(view, self.seq);
        let report = filter_for_ai(view, events);

        for event in report.kept {
            if self.journal.len() >= JOURNAL_CAPACITY {
                self.journal.pop_front();
            }

            self.journal.push_back(event);
        }
    }

    /// Drains the finished jobs.
    pub(super) fn drain_results(&mut self, view: &PlayerView) {
        let Some(results) = self.results.as_ref() else {
            return;
        };

        let mut messages = Vec::new();

        while let Ok(message) = results.try_recv() {
            messages.push(message);
        }

        for message in messages {
            self.client_stats = message.client_stats;
            self.budget = message.budget;

            // A late reply of an older turn is dropped (§5.3): its window is closed.
            if self.waiting != Some(message.turn_token) {
                continue;
            }

            self.waiting = None;
            self.polls_waiting = 0;
            self.handle_outcome(message.outcome, view);
        }
    }

    /// Applies one LLM outcome: statuses for the ladder, commands for the channel.
    fn handle_outcome(&mut self, outcome: ChatOutcome, view: &PlayerView) {
        self.stats.reported_input_tokens = self
            .stats
            .reported_input_tokens
            .saturating_add(u64::from(outcome.usage.prompt_tokens));
        self.stats.reported_output_tokens = self
            .stats
            .reported_output_tokens
            .saturating_add(u64::from(outcome.usage.completion_tokens));
        self.stats.reported_reasoning_tokens = self
            .stats
            .reported_reasoning_tokens
            .saturating_add(u64::from(outcome.usage.reasoning_tokens));

        match outcome.status {
            LlmStatus::Ok => {
                self.stats.replies = self.stats.replies.saturating_add(1);

                if outcome.reasoning_truncated {
                    self.stats.reasoning_truncated =
                        self.stats.reasoning_truncated.saturating_add(1);
                }

                // The reasoning trace is a diagnostic channel: it never becomes a
                // `Command` (the commands come from `tool_calls` alone). The report and
                // the game log read it from here.
                self.reasoning = outcome.reasoning;

                // The reasoning budget was overrun: the turn is passed without
                // spending a further request (§5.3 ladder), and the truncated trace
                // stays visible in the report/log.
                if outcome.reasoning_over_budget {
                    self.stats.reasoning_overruns = self.stats.reasoning_overruns.saturating_add(1);
                    self.signal = Some(DriverSignal::Pass);
                    self.status = DriverStatus::Ready;

                    return;
                }

                // A reply with no tool calls has nothing to execute. A thinking model
                // commonly answers with reasoning only; that is a Pass, not an empty
                // batch pretending to close the turn.
                if outcome.tool_calls.is_empty() {
                    if self.reasoning.is_some() {
                        self.stats.reasoning_only_passes =
                            self.stats.reasoning_only_passes.saturating_add(1);
                    }

                    self.signal = Some(DriverSignal::Pass);
                    self.status = DriverStatus::Ready;

                    return;
                }

                let report =
                    resolve_reply(self.slot, view, &outcome.tool_calls, &self.reply_settings);

                self.absorb_report(report);
                self.status = DriverStatus::Ready;
            }
            LlmStatus::Timeout => {
                self.stats.timeouts = self.stats.timeouts.saturating_add(1);
                self.status = DriverStatus::Failed {
                    message: format!("LLM timeout ({})", outcome.detail),
                };
            }
            LlmStatus::RateLimited => {
                self.stats.rate_limited = self.stats.rate_limited.saturating_add(1);
                self.status = DriverStatus::Failed {
                    message: format!("LLM rate limited ({})", outcome.detail),
                };
            }
            LlmStatus::MalformedResponse => {
                self.stats.malformed = self.stats.malformed.saturating_add(1);
                self.status = DriverStatus::Failed {
                    message: format!("LLM reply is not the protocol ({})", outcome.detail),
                };
            }
            LlmStatus::BudgetExhausted => {
                self.stats.budget_refusals = self.stats.budget_refusals.saturating_add(1);
                self.status = DriverStatus::Failed {
                    message: format!("LLM budget exhausted ({})", outcome.detail),
                };
            }
            LlmStatus::Error => {
                self.stats.errors = self.stats.errors.saturating_add(1);
                self.status = DriverStatus::Failed {
                    message: format!("LLM error ({})", outcome.detail),
                };
            }
        }
    }

    /// Turns one validated reply into the pending queue / strategy intents.
    fn absorb_report(&mut self, report: ResolutionReport) {
        self.stats.rejected_calls = self
            .stats
            .rejected_calls
            .saturating_add(report.rejected_count() as u32);
        self.stats.accepted_commands = self
            .stats
            .accepted_commands
            .saturating_add(report.accepted_count() as u32);
        self.stats.chat_lines = self.stats.chat_lines.saturating_add(report.chat as u32);

        const MAX_REJECTION_LOG: usize = 64;

        for rejection in &report.rejected {
            if self.rejections.len() < MAX_REJECTION_LOG {
                self.rejections.push(rejection.clone());
            }
        }

        const MAX_RECENT_COMMANDS: usize = 64;

        for command in &report.commands {
            if self.recent_commands.len() < MAX_RECENT_COMMANDS {
                self.recent_commands.push(format!("{command:?}"));
            }
        }

        if self.settings.mode == LlmMode::Hybrid {
            // §5.4: the LLM is the strategy — its intents go to the micro script, not to
            // the command channel. Chat is not a unit action: it passes through.
            for command in &report.commands {
                if matches!(command, Command::Chat(_)) {
                    self.pending.push_back(command.clone());
                }
            }

            for intent in &report.intents {
                // Chat is an output, not a unit goal; `end_turn` is the signal below.
                if !matches!(intent, ToolIntent::Chat { .. } | ToolIntent::EndTurn) {
                    self.planned.push(intent.clone());
                }
            }

            if report.end_turn {
                self.signal = Some(DriverSignal::EndTurn);
            }

            return;
        }

        self.pending.extend(report.commands);

        match self.settings.mode {
            LlmMode::TurnBased => {
                // §4.3: the batch is the whole turn; the model may also ask explicitly.
                self.signal = Some(DriverSignal::EndTurn);
            }
            LlmMode::RealTime => {
                if report.end_turn {
                    self.signal = Some(DriverSignal::EndTurn);
                }
            }
            LlmMode::Hybrid => {}
        }
    }

    /// The turn-level deadline in host polls (`request_deadline_polls`).
    pub(super) fn check_deadline(&mut self) {
        if self.waiting.is_none() {
            return;
        }

        self.polls_waiting = self.polls_waiting.saturating_add(1);

        if self.polls_waiting <= self.settings.request_deadline_polls.max(1) {
            return;
        }

        self.waiting = None;
        self.polls_waiting = 0;
        self.stats.timeouts = self.stats.timeouts.saturating_add(1);
        self.status = DriverStatus::Failed {
            message: format!(
                "LLM turn deadline: no reply in {} host polls",
                self.settings.request_deadline_polls
            ),
        };
    }
}
