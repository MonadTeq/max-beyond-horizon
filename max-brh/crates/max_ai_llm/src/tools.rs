//! The available actions: one tool schema per command the adapter may issue (§5.2).
//!
//! The schema is **one** value with three renderings, so the prompt and the API request
//! can never disagree:
//!
//! * [`tool_specs`] — the Rust-side descriptors (name, description, JSON Schema);
//! * [`openai_tools`] — the `tools` array of a `chat/completions` request (§5.2: the
//!   reply is accepted strictly as tool calls);
//! * [`prompt_lines`] — the compact "Available actions" block of the prompt texture
//!   (§5.1). The LLM sees the same names and fields it is allowed to call.
//!
//! # Type names are canonical tokens
//!
//! A `building`/`unit_type` argument is a **type token** ([`UnitType::tag`], e.g. `TANK`,
//! `LIGHTPLT`), never a user-defined name: renames (packets 36/43) are player input and
//! a prompt-injection vector (§5.5). [`unit_type_by_token`] is the only decoder, and it
//! is case-insensitive over the fixed 93-token table.
//!
//! # What is missing on purpose
//!
//! `upgrade` (the §5.2 sketch shows `{"tool": "upgrade", "unit_type": "tank"}`) is not in
//! the first tool set: packet **10** must be assembled from the team's 13-value upgrade
//! table (`max_core::research::upgrade_packet_values`), which is `TeamUnits` state — it
//! is not part of the `PlayerView` projection (§4.2), so the adapter cannot fill the
//! payload from its observation. Adding that table to the view is an additive change
//! (`N10`) for a later step; until then an `upgrade` call is dropped with the reason
//! [`RejectReason::UnknownTool`](crate::reply::RejectReason::UnknownTool), like any
//! other tool the adapter does not implement.

use max_types::enums::UnitType;
use serde_json::{json, Value};

/// Tool name of a movement order.
pub const TOOL_MOVE: &str = "move";
/// Tool name of an attack order.
pub const TOOL_ATTACK: &str = "attack";
/// Tool name of a stop order.
pub const TOOL_STOP: &str = "stop";
/// Tool name of a construction order (mobile builder / factory site).
pub const TOOL_BUILD: &str = "build";
/// Tool name of a production order (factory queue).
pub const TOOL_PRODUCE: &str = "produce";
/// Tool name of a mining allocation order.
pub const TOOL_ALLOCATE: &str = "allocate";
/// Tool name of a chat line.
pub const TOOL_CHAT: &str = "chat";
/// Tool name of the end-of-turn request.
pub const TOOL_END_TURN: &str = "end_turn";

/// Every tool the adapter implements, in the order the prompt lists them.
pub const TOOL_NAMES: [&str; 8] = [
    TOOL_MOVE,
    TOOL_ATTACK,
    TOOL_STOP,
    TOOL_BUILD,
    TOOL_PRODUCE,
    TOOL_ALLOCATE,
    TOOL_CHAT,
    TOOL_END_TURN,
];

/// One tool the adapter accepts (§5.2).
#[derive(Debug, Clone, PartialEq)]
pub struct ToolSpec {
    /// Tool name (`move`, `attack`, …).
    pub name: &'static str,
    /// One-line description for the model.
    pub description: &'static str,
    /// JSON Schema of the arguments (`{"type": "object", …}`).
    pub parameters: Value,
}

/// The full tool set of the adapter, in [`TOOL_NAMES`] order.
pub fn tool_specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: TOOL_MOVE,
            description: "Move one own unit to a map cell. The simulation builds the route.",
            parameters: json!({
                "type": "object",
                "properties": {
                    "unit": {"type": "integer", "description": "own unit id"},
                    "to": {
                        "type": "array",
                        "items": {"type": "integer"},
                        "minItems": 2,
                        "maxItems": 2,
                        "description": "[x, y] cell"
                    }
                },
                "required": ["unit", "to"],
                "additionalProperties": false
            }),
        },
        ToolSpec {
            name: TOOL_ATTACK,
            description: "Attack a visible enemy unit with one own armed unit.",
            parameters: json!({
                "type": "object",
                "properties": {
                    "unit": {"type": "integer", "description": "own unit id"},
                    "target_unit": {"type": "integer", "description": "visible enemy unit id"}
                },
                "required": ["unit", "target_unit"],
                "additionalProperties": false
            }),
        },
        ToolSpec {
            name: TOOL_STOP,
            description: "Cancel the route of one own unit (order await / clear path).",
            parameters: json!({
                "type": "object",
                "properties": {
                    "unit": {"type": "integer", "description": "own unit id"}
                },
                "required": ["unit"],
                "additionalProperties": false
            }),
        },
        ToolSpec {
            name: TOOL_BUILD,
            description: "Order a builder to construct a building on a cell.",
            parameters: json!({
                "type": "object",
                "properties": {
                    "unit": {"type": "integer", "description": "own builder unit id"},
                    "building": {"type": "string", "description": "canonical type token, e.g. LIGHTPLT"},
                    "at": {
                        "type": "array",
                        "items": {"type": "integer"},
                        "minItems": 2,
                        "maxItems": 2,
                        "description": "[x, y] cell"
                    }
                },
                "required": ["unit", "building", "at"],
                "additionalProperties": false
            }),
        },
        ToolSpec {
            name: TOOL_PRODUCE,
            description: "Put a unit type into the build queue of one own factory.",
            parameters: json!({
                "type": "object",
                "properties": {
                    "unit": {"type": "integer", "description": "own factory unit id"},
                    "unit_type": {"type": "string", "description": "canonical type token, e.g. TANK"},
                    "repeat": {"type": "boolean", "description": "repeat the build (default false)"}
                },
                "required": ["unit", "unit_type"],
                "additionalProperties": false
            }),
        },
        ToolSpec {
            name: TOOL_ALLOCATE,
            description: "Set the mining allocation of one own mine (sum at most 16).",
            parameters: json!({
                "type": "object",
                "properties": {
                    "unit": {"type": "integer", "description": "own mine unit id"},
                    "raw": {"type": "integer", "description": "workers on raw material"},
                    "fuel": {"type": "integer", "description": "workers on fuel"},
                    "gold": {"type": "integer", "description": "workers on gold"}
                },
                "required": ["unit", "raw", "fuel", "gold"],
                "additionalProperties": false
            }),
        },
        ToolSpec {
            name: TOOL_CHAT,
            description: "Send one short in-game chat line (host sanitizes and rate-limits it).",
            parameters: json!({
                "type": "object",
                "properties": {
                    "text": {"type": "string", "description": "plain text, at most 160 characters"}
                },
                "required": ["text"],
                "additionalProperties": false
            }),
        },
        ToolSpec {
            name: TOOL_END_TURN,
            description: "Finish this turn: no further orders are expected.",
            parameters: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
    ]
}

/// One tool by name.
pub fn tool_spec(name: &str) -> Option<ToolSpec> {
    tool_specs().into_iter().find(|spec| spec.name == name)
}

/// The `tools` array of an OpenAI-compatible `chat/completions` request (§5.2).
pub fn openai_tools() -> Vec<Value> {
    tool_specs()
        .into_iter()
        .map(|spec| {
            json!({
                "type": "function",
                "function": {
                    "name": spec.name,
                    "description": spec.description,
                    "parameters": spec.parameters
                }
            })
        })
        .collect()
}

/// The compact "Available actions" block of the prompt texture (§5.1).
///
/// One line per tool: `name {field:type, …}`. The JSON Schema of the API request is the
/// authority; this block is the cheap reminder of the names and fields, and it fits the
/// prompt budget without the schema boilerplate.
pub fn prompt_lines() -> String {
    tool_specs()
        .into_iter()
        .map(|spec| {
            let properties = spec
                .parameters
                .get("properties")
                .and_then(Value::as_object)
                .map(|properties| {
                    properties
                        .iter()
                        .map(|(name, schema)| {
                            let kind = schema
                                .get("type")
                                .and_then(Value::as_str)
                                .unwrap_or("unknown");
                            let kind = if kind == "array" {
                                "int2"
                            } else if kind == "integer" {
                                "int"
                            } else if kind == "boolean" {
                                "bool"
                            } else {
                                "str"
                            };
                            format!("{name}:{kind}")
                        })
                        .collect::<Vec<_>>()
                        .join(",")
                })
                .unwrap_or_default();

            format!("{}({properties})", spec.name)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Decodes a canonical type token (`TANK`, `LIGHTPLT`, …), case-insensitively.
///
/// Only the fixed token table is accepted: a user-defined unit name is not a type and
/// must never select behaviour (§5.5).
pub fn unit_type_by_token(token: &str) -> Option<UnitType> {
    UnitType::ALL
        .iter()
        .copied()
        .find(|unit_type| unit_type.tag().eq_ignore_ascii_case(token.trim()))
}

/// The canonical token of a type (the inverse of [`unit_type_by_token`]).
pub fn token_of(unit_type: UnitType) -> &'static str {
    unit_type.tag()
}

#[cfg(test)]
#[path = "tools_tests.rs"]
mod tests;
