//! The `PlayerDriver` host contract: configure, phases, poll, report and shutdown.
//!
//! Split from `driver` under HR-2.2; behaviour-neutral.

use super::worker::run_worker;
use super::*;

impl PlayerDriver for LlmDriver {
    fn manifest(&self) -> &DriverManifest {
        &self.manifest
    }

    fn configure(&mut self, config: &DriverConfig) -> Result<(), DriverError> {
        self.manifest.check()?;

        // A reconfigure (a new match on a reused driver) must not leak the previous
        // worker thread: drop its channels and join it before spawning another.
        self.jobs = None;
        self.results = None;

        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }

        if usize::from(config.slot.0) >= max_core::PLAYER_TEAM_COUNT {
            return Err(DriverError::Rejected(format!(
                "slot {:?} is not a playable team",
                config.slot
            )));
        }

        let settings = match self.explicit_settings.clone() {
            Some(settings) => settings,
            None => LlmSettings::from_driver_config(config)
                .map_err(|error| DriverError::Rejected(error.to_string()))?,
        };

        settings
            .validate()
            .map_err(|error| DriverError::Rejected(error.to_string()))?;

        if settings.requires_tls() && !self.transport.supports_https() {
            return Err(DriverError::Rejected(
                "the provider URL is https:// and the transport cannot speak TLS: enable the \
                 `tls` cargo feature of max_ai_llm or inject an HTTPS HttpTransport"
                    .to_string(),
            ));
        }

        self.apply_settings(settings.clone());
        self.slot = config.slot;
        self.config = Some(config.clone());
        self.stream = Some(AiEventStream::with_window(
            config.slot,
            max_core::observer::events::DEFAULT_HISTORY_WINDOW_TICKS,
        ));
        self.journal.clear();
        self.pending.clear();
        self.planned.clear();
        self.rejections.clear();
        self.recent_commands.clear();
        self.reasoning = None;
        self.signal = None;
        self.status = DriverStatus::Ready;
        self.stats = LlmStats::default();
        self.client_stats = ClientStats::default();
        self.budget = BudgetState::default();
        self.seq = 0;
        self.turn_token = 0;
        self.waiting = None;
        self.polls_waiting = 0;
        self.last_prompt = None;

        let (job_tx, job_rx) = bounded(JOB_CAPACITY);
        let (result_tx, result_rx) = bounded(RESULT_CAPACITY);
        let client = ChatClient::new(settings.provider.clone(), Arc::clone(&self.transport))
            .with_budget(settings.budget);

        self.worker = Some(
            thread::Builder::new()
                .name(format!("max-llm-{}", self.manifest.id))
                .spawn(move || run_worker(client, job_rx, result_tx))
                .map_err(|error| DriverError::Rejected(format!("LLM worker thread: {error}")))?,
        );
        self.jobs = Some(job_tx);
        self.results = Some(result_rx);
        self.started = true;

        Ok(())
    }

    fn on_phase(&mut self, phase: DriverPhase, view: &PlayerView) {
        if !self.started {
            return;
        }

        match phase {
            DriverPhase::MatchStart => {
                self.view = Some(view.clone());
                self.observe_events(view);
            }
            DriverPhase::TurnStart => {
                self.turn_token = self.turn_token.saturating_add(1);
                self.waiting = None;
                self.polls_waiting = 0;
                self.view = Some(view.clone());
                self.status = DriverStatus::Ready;
                self.stats.turns = self.stats.turns.saturating_add(1);
                self.rejections.clear();
                self.recent_commands.clear();
                self.reasoning = None;
                self.observe_events(view);
                self.compile_prompt(view);
                self.start_job(true);
            }
            DriverPhase::TurnTick => {
                self.view = Some(view.clone());
                self.observe_events(view);

                // Real time: the stream continues only while no job is in flight.
                if self.settings.mode == LlmMode::RealTime && self.waiting.is_none() {
                    self.compile_prompt(view);
                    self.start_job(false);
                }
            }
            DriverPhase::TurnEnd => {
                self.view = Some(view.clone());
                self.waiting = None;
                self.polls_waiting = 0;
            }
            DriverPhase::SiteSelect | DriverPhase::Deploy | DriverPhase::MatchEnd(_) => {}
        }
    }

    fn poll(&mut self, view: &PlayerView) -> Vec<Command> {
        self.view = Some(view.clone());
        self.observe_events(view);

        if self.status.is_failed() {
            self.pending.clear();
            self.signal = None;

            return Vec::new();
        }

        self.drain_results(view);
        self.check_deadline();

        if self.status.is_failed() {
            self.pending.clear();
            self.signal = None;

            return Vec::new();
        }

        // Real time: keep the stream going with the freshest observation.
        if self.settings.mode == LlmMode::RealTime && self.waiting.is_none() && self.jobs.is_some()
        {
            self.compile_prompt(view);
            self.start_job(false);
        }

        self.pending.drain(..).collect()
    }

    fn signal(&mut self) -> Option<DriverSignal> {
        self.signal.take()
    }

    fn status(&self) -> DriverStatus {
        self.status.clone()
    }

    fn report(&self) -> Option<DriverReport> {
        Some(DriverReport {
            id: self.manifest.id.clone(),
            name: self.manifest.name.clone(),
            model: self.settings.provider.model.clone(),
            turns: self.stats.turns,
            calls: self.stats.jobs,
            commands: self.stats.accepted_commands,
            rejected: self.stats.rejected_calls,
            failed_calls: self
                .stats
                .errors
                .saturating_add(self.stats.timeouts)
                .saturating_add(self.stats.rate_limited)
                .saturating_add(self.stats.malformed)
                .saturating_add(self.stats.budget_refusals),
            input_tokens: self.stats.reported_input_tokens,
            output_tokens: self.stats.reported_output_tokens,
            reasoning_tokens: self.stats.reported_reasoning_tokens,
            reasoning: self.reasoning.clone(),
            last_prompt_tokens: self.stats.last_prompt_tokens as u64,
            last_prompt: self
                .last_prompt
                .as_ref()
                .map(|prompt| prompt.texture.clone()),
            recent_commands: self.recent_commands.clone(),
        })
    }

    fn shutdown(&mut self) {
        self.jobs = None;
        self.results = None;

        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }

        self.stream = None;
        self.journal.clear();
        self.pending.clear();
        self.planned.clear();
        self.reasoning = None;
        self.signal = None;
        self.view = None;
        self.waiting = None;
        self.started = false;
        self.status = DriverStatus::Ready;
    }
}
