//! Reply → `Command`: schema validation, semantic checks, payload assembly (§5.2).
//!
//! The reply is **untrusted input**. The adapter resolves it in four steps, in this
//! order, and a call that fails any of them is dropped with a reason and never reaches
//! the command channel:
//!
//! 1. **Schema** — the arguments must be a JSON object whose keys are exactly the fields
//!    of the tool (§5.2 item 1). An unknown tool or an extra field is a rejection, not a
//!    guess; a missing/wrong-typed field is a rejection too.
//! 2. **Semantics** — the unit must exist in the observation, belong to the slot
//!    (the view only carries own units, so "foreign" cannot even be named) and be alive;
//!    the order must be legal for that type (a builder constructs, a factory produces,
//!    a mine allocates, an armed unit attacks) and the cell/target must be in bounds or
//!    visible (§5.2 item 2). The predicates are the simulation's own
//!    ([`max_core::production::can_build`], [`max_core::production::is_factory`],
//!    [`max_core::production::is_mobile_builder`]).
//! 3. **Command assembly** — only through the shared constructors of
//!    [`max_core::order_build`], which pick the payload level P0–P5 from the new order
//!    exactly as the human's menu does (§5.2 item 3). The adapter never writes packet
//!    bytes and never invents payload fields.
//! 4. **Rate limits** — the accepted batch is bounded by
//!    [`ReplySettings::max_tool_calls_per_turn`] (the LLM-sized budget on top of the
//!    host's [`max_drivers::OrderLimits`]) and the chat lines by
//!    [`ReplySettings::max_chat_per_turn`], and a chat line is sanitized with
//!    [`max_drivers::sanitize_chat`] (owner decision 2026-12-01: the LLM may talk, the
//!    host cleans and rate-limits it).
//!
//! Everything the engine still rejects (`UnknownUnit`/`Malformed` in
//! `events::apply_command`) stays the engine's call — "the server decides legality",
//! exactly as for a human (§4.4).

use max_core::enums::{UnitOrder, UnitOrderState};
use max_core::geo::{Point, MAP_HEIGHT, MAP_WIDTH};
use max_core::input::{Command, Packet18Chat};
use max_core::observer::{PlayerView, ViewEnemyUnit, ViewUnit};
use max_core::order_build::{move_order_from_source, order_from_source, OrderSource};
use max_core::production;
use max_core::team::TeamId;
use max_core::unit::UnitId;
use serde_json::{Map, Value};

use crate::client::ToolCall;
use crate::tools::{self, TOOL_NAMES};

/// Number of tools the adapter accepts (the size of the intent set).
pub const TOOL_INTENT_COUNT: usize = TOOL_NAMES.len();

/// One validated intention of the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolIntent {
    /// Walk an own unit to a cell (`ORDER_MOVE`, packet 08/P3).
    Move {
        /// Own unit.
        unit: u16,
        /// Destination cell.
        to: Point,
    },
    /// Attack a visible enemy (`ORDER_MOVE_TO_ATTACK`, packet 08/P3).
    Attack {
        /// Own unit.
        unit: u16,
        /// Visible enemy.
        target_unit: u16,
    },
    /// Cancel the route (`ORDER_AWAIT`/`CLEAR_PATH`, packet 08/P3).
    Stop {
        /// Own unit.
        unit: u16,
    },
    /// Construct a building (`ORDER_BUILD`, packet 08/P4).
    Build {
        /// Own builder.
        unit: u16,
        /// Building type.
        building: max_types::enums::UnitType,
        /// Site cell.
        at: Point,
    },
    /// Queue a unit in a factory (`ORDER_BUILD`, packet 08/P4).
    Produce {
        /// Own factory.
        unit: u16,
        /// Unit type.
        unit_type: max_types::enums::UnitType,
        /// Repeat the build.
        repeat: bool,
    },
    /// Set the mining allocation (`ORDER_NEW_ALLOCATE`, packet 08/P5).
    Allocate {
        /// Own mine.
        unit: u16,
        /// Workers on raw material.
        raw: u8,
        /// Workers on fuel.
        fuel: u8,
        /// Workers on gold.
        gold: u8,
    },
    /// One chat line (packet 18).
    Chat {
        /// Sanitized text.
        text: String,
    },
    /// Finish the turn.
    EndTurn,
}

/// Why the adapter dropped a tool call (§5.2: "отброс с причиной").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RejectReason {
    /// The tool is not in the adapter's tool set (`upgrade` is a known example).
    UnknownTool,
    /// The arguments carry a field the tool does not define.
    UnknownField,
    /// The arguments are not the tool's JSON object (bad JSON, missing/wrong type).
    Malformed,
    /// The unit id is not in the observation's own units.
    UnknownOwnUnit,
    /// The unit is destroyed (`hits == 0`).
    DeadUnit,
    /// The unit cannot move (stationary / in transit).
    UnitCannotMove,
    /// The destination is outside the map or the order cannot be built.
    IllegalDestination,
    /// The unit cannot attack (no ammo, or the target is not a visible enemy).
    UnitCannotAttack,
    /// The target unit is not visible to the slot.
    UnknownEnemy,
    /// The type cannot construct that building.
    UnitCannotBuild,
    /// The type cannot produce that unit.
    UnitCannotProduce,
    /// The unit is not a mine (no mining allocation).
    UnitCannotAllocate,
    /// The allocation does not fit the mine's capacity.
    InvalidAllocation,
    /// The per-turn tool-call budget is spent.
    OrderBudgetExceeded,
    /// The per-turn chat budget is spent.
    ChatBudgetExceeded,
    /// The slot configuration disabled chat.
    ChatDisabled,
}

impl RejectReason {
    /// Log/HUD wording.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UnknownTool => "unknown tool",
            Self::UnknownField => "unknown field",
            Self::Malformed => "malformed arguments",
            Self::UnknownOwnUnit => "unknown own unit",
            Self::DeadUnit => "unit is destroyed",
            Self::UnitCannotMove => "unit cannot move",
            Self::IllegalDestination => "illegal destination",
            Self::UnitCannotAttack => "unit cannot attack",
            Self::UnknownEnemy => "unknown enemy",
            Self::UnitCannotBuild => "unit cannot build that",
            Self::UnitCannotProduce => "unit cannot produce that",
            Self::UnitCannotAllocate => "unit is not a mine",
            Self::InvalidAllocation => "invalid mining allocation",
            Self::OrderBudgetExceeded => "order budget exceeded",
            Self::ChatBudgetExceeded => "chat budget exceeded",
            Self::ChatDisabled => "chat disabled",
        }
    }
}

/// One dropped call with its reason and a detail line (the driver's rejection report).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RejectedCall {
    /// Tool name as the model sent it.
    pub tool: String,
    /// Why the call was dropped.
    pub reason: RejectReason,
    /// What exactly was wrong (`"unit 99 is not in the observation"`).
    pub detail: String,
}

/// Limits applied to one reply (§4.4 + the LLM-sized budget of §5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplySettings {
    /// Tool calls one reply may contribute.
    pub max_tool_calls_per_turn: usize,
    /// Chat lines one reply may carry.
    pub max_chat_per_turn: usize,
    /// Whether chat is allowed at all (owner decision 2026-12-01).
    pub allow_chat: bool,
}

impl Default for ReplySettings {
    fn default() -> Self {
        Self {
            max_tool_calls_per_turn: crate::config::DEFAULT_MAX_TOOL_CALLS_PER_TURN,
            max_chat_per_turn: crate::config::DEFAULT_MAX_CHAT_PER_TURN,
            allow_chat: true,
        }
    }
}

/// The result of resolving one reply: the commands to submit, what was dropped and
/// whether the model asked to close the turn.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResolutionReport {
    /// Commands in the model's order (the order is the submission order, §4.6.5).
    pub commands: Vec<Command>,
    /// Dropped calls with reasons.
    pub rejected: Vec<RejectedCall>,
    /// The model asked to finish the turn (`end_turn`) or the batch was the whole
    /// turn-based answer.
    pub end_turn: bool,
    /// Accepted intents, in order (diagnostics/tests).
    pub intents: Vec<ToolIntent>,
    /// Chat lines accepted.
    pub chat: usize,
}

impl ResolutionReport {
    /// Accepted commands.
    pub fn accepted_count(&self) -> usize {
        self.commands.len()
    }

    /// Dropped calls.
    pub fn rejected_count(&self) -> usize {
        self.rejected.len()
    }

    /// One log line: `2 rejected (unknown tool: upgrade; unknown own unit: unit 99)`.
    pub fn rejection_summary(&self) -> String {
        if self.rejected.is_empty() {
            return String::new();
        }

        let list = self
            .rejected
            .iter()
            .map(|rejection| format!("{}: {}", rejection.reason.as_str(), rejection.detail))
            .collect::<Vec<_>>()
            .join("; ");

        format!("{} rejected ({list})", self.rejected.len())
    }
}

// The `reply` body is split by concern into private child modules (HR-2.2);
// their items are re-exported below, so the `crate::reply::*` paths are unchanged.
mod command;
mod fields;
mod resolve;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::command::intent_command;
pub use self::resolve::resolve_reply;

#[cfg(test)]
#[path = "reply_tests.rs"]
mod tests;
