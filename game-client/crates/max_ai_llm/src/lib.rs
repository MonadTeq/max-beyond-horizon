//! `max_ai_llm` — the LLM player driver of M.A.X. BRH.
//!
//! Design: `max-brh-docs/architecture/ai-plugin-design.md` §5 (the LLM path) and the
//! owner decisions of §9.0: an **OpenAI-compatible** HTTP interface with a swappable
//! provider, the provider/model/key configured **per slot** (N11), the LLM allowed to
//! chat, and `BuiltinForTurn` as the default fallback. Phase F2 (`ai-plugin-design.md`
//! §7.2) covers the event stream; this crate is the remaining part of F2 — the LLM
//! adapter.
//!
//! # The pipeline
//!
//! ```text
//!   PlayerView (FogOfWar) + AiVisibleEvent journal
//!         │
//!         ▼  prompt::PromptCompactor           §5.1 — a compact text state, token-budgeted
//!   chat/completions (tool calls)                §5.3 — client::ChatClient, retries/statuses
//!         │
//!         ▼  reply::resolve_reply              §5.2 — schema + semantic validation
//!   Command (order_build constructors only)      §3.4 — the same channel a human uses
//!         │
//!         ▼  driver::LlmDriver (PlayerDriver)  §4.1 — sync poll over an adapter thread
//!   DriverHost → ownership filter → command queue
//! ```
//!
//! # What the crate never does
//!
//! * it never reads or writes the simulation (`GameState`, `StateRef`, `ai_mut`) — its
//!   only input is the owned [`max_core::observer::PlayerView`] projection plus the
//!   per-slot event journal (§4.6.3, the Fair Play rule);
//! * it never runs the pathfinder or assembles packet bytes: every order goes through
//!   [`max_core::order_build`], the same constructors the human's menus use (§5.2 item 3);
//! * it never blocks the host: the HTTP round trip happens in the adapter's own worker
//!   thread and `poll` only drains a bounded channel (§4.1, N6).
//!
//! # Prompt safety (§5.5)
//!
//! The prompt carries unit ids, canonical type tokens ([`max_types::enums::UnitType::tag`])
//! and numbers — never user-defined names (renames, packets 36/43) and never the API
//! key. Strings that do reach the prompt (chat lines, industry messages) are sanitized
//! and length-bounded. The reply is untrusted: unknown tools/fields and any intent the
//! observation does not justify are dropped with a reason ([`reply::ResolutionReport`]),
//! and the host's ownership filter is the second line of defence (§4.4).
//!
//! # Determinism (N2, gate "replay without the LLM")
//!
//! The LLM is non-deterministic by nature; the port does not try to make it
//! deterministic. What it guarantees is what the design requires: the LLM's output
//! enters the simulation as ordinary `Command`s, so a match recorded with
//! [`replay::CommandLog`] plays back **without any LLM call** and reproduces the same
//! `snapshot_bytes` (the recorded commands are the whole input).

#![forbid(unsafe_code)]

pub mod client;
pub mod config;
pub mod driver;
pub mod http;
pub mod hybrid;
pub mod prompt;
pub mod replay;
pub mod reply;
pub mod tools;

pub use client::{
    truncate_reasoning, BudgetState, ChatClient, ChatOutcome, ChatRequest, ClientStats, LlmStatus,
    Message, RetryPolicy, ToolCall, Usage,
};
pub use config::{
    ConfigError, LlmMode, LlmSettings, PromptSettings, ProviderConfig, ReasoningEffort,
    SlotProviders, TokenBudgetConfig, DEFAULT_BASE_URL, DEFAULT_MODEL,
};
pub use driver::{
    llm_manifest, model_driver_id, slot_driver_id, LlmDriver, LlmStats, LLM_DRIVER_ID,
    LLM_DRIVER_ID_PREFIX, LLM_DRIVER_VERSION,
};
pub use http::{
    HttpRequest, HttpResponse, HttpTransport, MockResponse, MockTransport, TcpHttpTransport,
    TransportError,
};
pub use hybrid::{
    DeterministicMicro, HybridDriver, MicroOutcome, MicroScript, MicroSettings, StrategyPlan,
};
pub use prompt::{
    estimate_tokens, CompactOptions, CompactPrompt, CompactStats, PromptCompactor, TrimStep,
};
pub use replay::{CommandLog, RecordedStep};
pub use reply::{
    intent_command, resolve_reply, RejectReason, RejectedCall, ReplySettings, ResolutionReport,
    ToolIntent, TOOL_INTENT_COUNT,
};
pub use tools::{openai_tools, prompt_lines, tool_spec, tool_specs, ToolSpec, TOOL_NAMES};
