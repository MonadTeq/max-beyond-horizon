//! Driver construction, accessors and the slot settings.
//!
//! Split from `driver` under HR-2.2; behaviour-neutral.

use super::manifest::{llm_manifest, model_driver_id, slot_driver_id};
use super::*;

impl LlmDriver {
    /// The adapter with the defaults of §5.3; the slot settings come from
    /// `DriverConfig::settings` in [`PlayerDriver::configure`].
    pub fn new() -> Self {
        Self::build(
            LLM_DRIVER_ID.to_string(),
            "LLM (OpenAI-compatible)".to_string(),
            None,
            Arc::new(TcpHttpTransport::new()),
        )
    }

    /// The adapter of one **per-slot** provider document (N11): the manifest carries the
    /// model as the player name (owner decision 2026-12-01, §6.3), so the HUD/lobby can
    /// name the opponent.
    pub fn with_settings(settings: LlmSettings) -> Self {
        let id = model_driver_id(&settings.provider.model);
        let name = settings.provider.model.clone();

        Self::build(id, name, Some(settings), Arc::new(TcpHttpTransport::new()))
    }

    /// [`Self::with_settings`] with an explicit per-slot id (two slots may play the same
    /// model; the host refuses duplicate ids, §6.2).
    pub fn with_settings_for_slot(settings: LlmSettings, slot: TeamId) -> Self {
        let id = slot_driver_id(&settings.provider.model, slot);
        let name = settings.provider.model.clone();

        Self::build(id, name, Some(settings), Arc::new(TcpHttpTransport::new()))
    }

    /// The adapter with an injected transport (the gates' fake; a host-provided TLS
    /// transport).
    pub fn with_transport(
        settings: LlmSettings,
        transport: Arc<dyn HttpTransport>,
        id: impl Into<String>,
    ) -> Self {
        let name = settings.provider.model.clone();

        Self::build(id.into(), name, Some(settings), transport)
    }

    fn build(
        id: String,
        name: String,
        settings: Option<LlmSettings>,
        transport: Arc<dyn HttpTransport>,
    ) -> Self {
        let initial = settings.clone().unwrap_or_default();

        Self {
            manifest: llm_manifest(&id, &name),
            explicit_settings: settings,
            transport,
            config: None,
            slot: TeamId(0),
            compactor: PromptCompactor::with_options(crate::prompt::CompactOptions::from_settings(
                &initial.prompt,
            )),
            reply_settings: ReplySettings {
                max_tool_calls_per_turn: initial.max_tool_calls_per_turn,
                max_chat_per_turn: initial.max_chat_per_turn,
                allow_chat: initial.allow_chat,
            },
            settings: initial,
            jobs: None,
            results: None,
            worker: None,
            stream: None,
            journal: VecDeque::new(),
            view: None,
            pending: VecDeque::new(),
            planned: Vec::new(),
            rejections: Vec::new(),
            recent_commands: Vec::new(),
            reasoning: None,
            signal: None,
            status: DriverStatus::Ready,
            stats: LlmStats::default(),
            client_stats: ClientStats::default(),
            budget: BudgetState::default(),
            seq: 0,
            turn_token: 0,
            waiting: None,
            polls_waiting: 0,
            started: false,
            last_prompt: None,
        }
    }

    /// The counters of this driver.
    pub const fn stats(&self) -> LlmStats {
        self.stats
    }

    /// The client counters (requests, retries, reported usage).
    pub const fn client_stats(&self) -> ClientStats {
        self.client_stats
    }

    /// What the slot's budget has spent.
    pub const fn budget_state(&self) -> BudgetState {
        self.budget
    }

    /// The model this slot plays (N10: the replay header records it).
    pub fn model(&self) -> &str {
        &self.settings.provider.model
    }

    /// The last compacted prompt (diagnostics/tests: format and token accounting).
    pub fn last_prompt(&self) -> Option<&CompactPrompt> {
        self.last_prompt.as_ref()
    }

    /// The strategy intents of the last batch — the hybrid seam of §5.4.
    ///
    /// Empty unless the slot runs in [`LlmMode::Hybrid`]: there the driver does not turn
    /// the model's intents into commands itself; it hands them to the micro script.
    pub fn take_planned_intents(&mut self) -> Vec<ToolIntent> {
        std::mem::take(&mut self.planned)
    }

    /// The tool calls the validator dropped in the current turn, with their reasons
    /// (§5.2 item 1, §4.4: the driver's rejection report).
    pub fn rejections(&self) -> &[crate::reply::RejectedCall] {
        &self.rejections
    }

    /// Whether a reply is still awaited.
    pub const fn is_waiting(&self) -> bool {
        self.waiting.is_some()
    }

    /// Applies the slot settings (shared by the constructor and `configure`).
    pub(super) fn apply_settings(&mut self, settings: LlmSettings) {
        self.compactor = PromptCompactor::with_options(
            crate::prompt::CompactOptions::from_settings(&settings.prompt),
        );
        self.reply_settings = ReplySettings {
            max_tool_calls_per_turn: settings.max_tool_calls_per_turn,
            max_chat_per_turn: settings.max_chat_per_turn,
            allow_chat: settings.allow_chat,
        };
        self.settings = settings;
    }
}
