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

/// Resolves the tool calls of one reply into commands (§5.2).
///
/// `slot` is the team of the driver (the view already carries only its units);
/// `view` is the latest observation. The function is pure: same reply + same view →
/// same commands, no I/O, no clock (N9).
pub fn resolve_reply(
    slot: TeamId,
    view: &PlayerView,
    calls: &[ToolCall],
    settings: &ReplySettings,
) -> ResolutionReport {
    let mut report = ResolutionReport::default();

    for call in calls {
        if report.commands.len() >= settings.max_tool_calls_per_turn {
            report.rejected.push(RejectedCall {
                tool: call.name.clone(),
                reason: RejectReason::OrderBudgetExceeded,
                detail: format!("the batch already holds {} commands", report.commands.len()),
            });

            continue;
        }

        if call.name == tools::TOOL_CHAT && report.chat >= settings.max_chat_per_turn {
            report.rejected.push(RejectedCall {
                tool: call.name.clone(),
                reason: RejectReason::ChatBudgetExceeded,
                detail: format!("{} chat lines already accepted", report.chat),
            });

            continue;
        }

        match resolve_call(slot, view, call, settings) {
            Ok(intent) => match intent {
                ToolIntent::EndTurn => {
                    report.end_turn = true;
                    report.intents.push(intent);
                }
                ToolIntent::Chat { text } => {
                    report.chat += 1;
                    report.intents.push(ToolIntent::Chat { text: text.clone() });
                    report.commands.push(Command::Chat(Packet18Chat {
                        sender: slot,
                        message: text,
                    }));
                }
                other => {
                    if let Some(command) = intent_command(view, &other) {
                        report.intents.push(other);
                        report.commands.push(command);
                    } else {
                        report.rejected.push(RejectedCall {
                            tool: call.name.clone(),
                            reason: RejectReason::Malformed,
                            detail: "the observation cannot supply the payload fields".to_string(),
                        });
                    }
                }
            },
            Err(mut rejection) => {
                // The low-level field checks do not know the tool name; the report must.
                if rejection.tool.is_empty() {
                    rejection.tool = call.name.clone();
                }

                report.rejected.push(rejection);
            }
        }
    }

    report
}

/// Resolves one call to an intent, or a rejection.
fn resolve_call(
    _slot: TeamId,
    view: &PlayerView,
    call: &ToolCall,
    settings: &ReplySettings,
) -> Result<ToolIntent, RejectedCall> {
    let reject = |reason: RejectReason, detail: String| RejectedCall {
        tool: call.name.clone(),
        reason,
        detail,
    };

    let Some(spec) = tools::tool_spec(&call.name) else {
        return Err(reject(
            RejectReason::UnknownTool,
            format!("`{}` is not one of the adapter's tools", call.name),
        ));
    };

    let arguments: Value = serde_json::from_str(&call.arguments).map_err(|error| {
        reject(
            RejectReason::Malformed,
            format!("arguments are not JSON: {error}"),
        )
    })?;
    let object = arguments.as_object().ok_or_else(|| {
        reject(
            RejectReason::Malformed,
            "arguments are not a JSON object".to_string(),
        )
    })?;

    check_fields(object, spec.name).map_err(|(field, reason)| {
        reject(
            reason,
            format!("field `{field}` is not part of `{}`", spec.name),
        )
    })?;

    match spec.name {
        tools::TOOL_MOVE => {
            let unit = own_unit(view, int_field(object, "unit")?)?;
            let to = point_field(object, "to")?;

            ensure_mobile(unit)?;

            if !in_bounds(to) {
                return Err(reject(
                    RejectReason::IllegalDestination,
                    format!("cell {},{} is outside the map", to.x, to.y),
                ));
            }

            Ok(ToolIntent::Move { unit: unit.id, to })
        }
        tools::TOOL_ATTACK => {
            let unit = own_unit(view, int_field(object, "unit")?)?;
            let target = int_field(object, "target_unit")?;
            let enemy = visible_enemy(view, target)?;

            if unit.ammo == 0 {
                return Err(reject(
                    RejectReason::UnitCannotAttack,
                    format!("unit {} has no ammo", unit.id),
                ));
            }

            if enemy.spotted && enemy.hits == Some(0) {
                return Err(reject(
                    RejectReason::UnknownEnemy,
                    format!("enemy {} is destroyed", enemy.id),
                ));
            }

            Ok(ToolIntent::Attack {
                unit: unit.id,
                target_unit: enemy.id,
            })
        }
        tools::TOOL_STOP => {
            let unit = own_unit(view, int_field(object, "unit")?)?;

            Ok(ToolIntent::Stop { unit: unit.id })
        }
        tools::TOOL_BUILD => {
            let unit = own_unit(view, int_field(object, "unit")?)?;
            let building = type_field(object, "building")?;
            let at = point_field(object, "at")?;

            if !production::is_mobile_builder(unit.unit_type) {
                return Err(reject(
                    RejectReason::UnitCannotBuild,
                    format!("{} is not a mobile builder", unit.unit_type.tag()),
                ));
            }

            if !production::can_build(unit.unit_type, building) {
                return Err(reject(
                    RejectReason::UnitCannotBuild,
                    format!(
                        "{} cannot construct {}",
                        unit.unit_type.tag(),
                        building.tag()
                    ),
                ));
            }

            if !in_bounds(at) {
                return Err(reject(
                    RejectReason::IllegalDestination,
                    format!("cell {},{} is outside the map", at.x, at.y),
                ));
            }

            Ok(ToolIntent::Build {
                unit: unit.id,
                building,
                at,
            })
        }
        tools::TOOL_PRODUCE => {
            let unit = own_unit(view, int_field(object, "unit")?)?;
            let unit_type = type_field(object, "unit_type")?;

            if !production::is_factory(unit.unit_type) {
                return Err(reject(
                    RejectReason::UnitCannotProduce,
                    format!("{} is not a factory", unit.unit_type.tag()),
                ));
            }

            if !production::can_build(unit.unit_type, unit_type) {
                return Err(reject(
                    RejectReason::UnitCannotProduce,
                    format!(
                        "{} cannot produce {}",
                        unit.unit_type.tag(),
                        unit_type.tag()
                    ),
                ));
            }

            let repeat = match object.get("repeat") {
                None => false,
                Some(Value::Bool(value)) => *value,
                Some(_) => {
                    return Err(reject(
                        RejectReason::Malformed,
                        "`repeat` must be a boolean".to_string(),
                    ));
                }
            };

            Ok(ToolIntent::Produce {
                unit: unit.id,
                unit_type,
                repeat,
            })
        }
        tools::TOOL_ALLOCATE => {
            let unit = own_unit(view, int_field(object, "unit")?)?;
            let raw = small_int(object, "raw")?;
            let fuel = small_int(object, "fuel")?;
            let gold = small_int(object, "gold")?;

            if unit.total_mining == 0 && unit.unit_type != max_types::enums::UnitType::MiningStation
            {
                return Err(reject(
                    RejectReason::UnitCannotAllocate,
                    format!("unit {} is not a mine", unit.id),
                ));
            }

            let total = u16::from(raw) + u16::from(fuel) + u16::from(gold);
            let capacity = if unit.total_mining == 0 {
                max_core::alloc::MINING_CAPACITY as u16
            } else {
                u16::from(unit.total_mining)
            };

            if total == 0 || total > capacity {
                return Err(reject(
                    RejectReason::InvalidAllocation,
                    format!("allocation {total} must be 1..={capacity}"),
                ));
            }

            Ok(ToolIntent::Allocate {
                unit: unit.id,
                raw,
                fuel,
                gold,
            })
        }
        tools::TOOL_CHAT => {
            if !settings.allow_chat {
                return Err(reject(
                    RejectReason::ChatDisabled,
                    "the slot configuration disables chat".to_string(),
                ));
            }

            let text = string_field(object, "text")?;
            let text = max_drivers::sanitize_chat(&text);

            if text.is_empty() {
                return Err(reject(
                    RejectReason::Malformed,
                    "the chat line is empty after sanitization".to_string(),
                ));
            }

            Ok(ToolIntent::Chat { text })
        }
        tools::TOOL_END_TURN => Ok(ToolIntent::EndTurn),
        other => Err(reject(
            RejectReason::UnknownTool,
            format!("`{other}` is not one of the adapter's tools"),
        )),
    }
}

/// Builds the `Command` of one intent with the shared constructors (§5.2 item 3).
///
/// Public because the hybrid's micro script ([`crate::hybrid::DeterministicMicro`])
/// rebuilds each plan goal against the **current** observation: a unit that died
/// between the plan and its execution yields `None` and the goal is skipped.
pub fn intent_command(view: &PlayerView, intent: &ToolIntent) -> Option<Command> {
    match intent {
        ToolIntent::Move { unit, to } => {
            let view_unit = view
                .own_units
                .iter()
                .find(|candidate| candidate.id == *unit)?;
            let source = OrderSource::from_view(view_unit);

            move_order_from_source(&source, UnitId(*unit), *to)
        }
        ToolIntent::Attack { unit, target_unit } => {
            let view_unit = view
                .own_units
                .iter()
                .find(|candidate| candidate.id == *unit)?;
            let enemy = view
                .visible_units
                .iter()
                .find(|candidate| candidate.id == *target_unit)?;
            let mut source = OrderSource::from_view(view_unit);
            source.move_to = enemy.grid;
            source.fire_on = enemy.grid;
            source.enemy_unit = Some(UnitId(enemy.id));

            order_from_source(
                &source,
                UnitId(*unit),
                UnitOrder::MoveToAttack,
                UnitOrderState::Init,
                source.disabled_reaction_fire,
            )
        }
        ToolIntent::Stop { unit } => {
            let view_unit = view
                .own_units
                .iter()
                .find(|candidate| candidate.id == *unit)?;
            let mut source = OrderSource::from_view(view_unit);
            source.enemy_unit = None;

            order_from_source(
                &source,
                UnitId(*unit),
                UnitOrder::Await,
                UnitOrderState::ClearPath,
                source.disabled_reaction_fire,
            )
        }
        ToolIntent::Build { unit, building, at } => {
            let view_unit = view
                .own_units
                .iter()
                .find(|candidate| candidate.id == *unit)?;
            let mut source = OrderSource::from_view(view_unit);
            source.build_list = vec![*building];
            source.move_to = *at;

            order_from_source(
                &source,
                UnitId(*unit),
                UnitOrder::Build,
                UnitOrderState::Init,
                source.disabled_reaction_fire,
            )
        }
        ToolIntent::Produce {
            unit,
            unit_type,
            repeat,
        } => {
            let view_unit = view
                .own_units
                .iter()
                .find(|candidate| candidate.id == *unit)?;
            let mut source = OrderSource::from_view(view_unit);
            source.build_list = vec![*unit_type];
            source.repeat_build = *repeat;
            source.move_to = view_unit.grid;

            order_from_source(
                &source,
                UnitId(*unit),
                UnitOrder::Build,
                UnitOrderState::Init,
                source.disabled_reaction_fire,
            )
        }
        ToolIntent::Allocate {
            unit,
            raw,
            fuel,
            gold,
        } => {
            let view_unit = view
                .own_units
                .iter()
                .find(|candidate| candidate.id == *unit)?;
            let mut source = OrderSource::from_view(view_unit);
            source.raw_mining = *raw;
            source.fuel_mining = *fuel;
            source.gold_mining = *gold;

            order_from_source(
                &source,
                UnitId(*unit),
                UnitOrder::NewAllocate,
                UnitOrderState::Init,
                source.disabled_reaction_fire,
            )
        }
        ToolIntent::Chat { .. } | ToolIntent::EndTurn => None,
    }
}

/// Rejects a field the tool does not define (and unknown keys in general).
fn check_fields(object: &Map<String, Value>, tool: &str) -> Result<(), (String, RejectReason)> {
    let allowed: &[&str] = match tool {
        tools::TOOL_MOVE => &["unit", "to"],
        tools::TOOL_ATTACK => &["unit", "target_unit"],
        tools::TOOL_STOP => &["unit"],
        tools::TOOL_BUILD => &["unit", "building", "at"],
        tools::TOOL_PRODUCE => &["unit", "unit_type", "repeat"],
        tools::TOOL_ALLOCATE => &["unit", "raw", "fuel", "gold"],
        tools::TOOL_CHAT => &["text"],
        _ => &[],
    };

    for key in object.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err((key.clone(), RejectReason::UnknownField));
        }
    }

    Ok(())
}

fn int_field(object: &Map<String, Value>, field: &str) -> Result<u16, RejectedCall> {
    match object.get(field) {
        Some(Value::Number(number)) => number
            .as_u64()
            .filter(|value| *value <= u64::from(u16::MAX))
            .map(|value| value as u16)
            .ok_or_else(|| malformed(field, "must be a non-negative integer")),
        Some(_) => Err(malformed(field, "must be an integer")),
        None => Err(malformed(field, "is required")),
    }
}

fn small_int(object: &Map<String, Value>, field: &str) -> Result<u8, RejectedCall> {
    let value = int_field(object, field)?;

    u8::try_from(value).map_err(|_| malformed(field, "must be 0..=255"))
}

fn point_field(object: &Map<String, Value>, field: &str) -> Result<Point, RejectedCall> {
    let Some(Value::Array(items)) = object.get(field) else {
        return Err(malformed(field, "must be an [x, y] array"));
    };

    if items.len() != 2 {
        return Err(malformed(field, "must have exactly two elements"));
    }

    let mut coordinates = [0i16; 2];

    for (index, item) in items.iter().enumerate() {
        let value = item
            .as_i64()
            .filter(|value| *value >= i64::from(i16::MIN) && *value <= i64::from(i16::MAX))
            .ok_or_else(|| malformed(field, "coordinates must be integers"))?;
        coordinates[index] = value as i16;
    }

    Ok(Point::new(coordinates[0], coordinates[1]))
}

fn type_field(
    object: &Map<String, Value>,
    field: &str,
) -> Result<max_types::enums::UnitType, RejectedCall> {
    let Some(Value::String(token)) = object.get(field) else {
        return Err(malformed(field, "must be a canonical type token"));
    };

    tools::unit_type_by_token(token).ok_or_else(|| {
        malformed(
            field,
            "is not a canonical type token (use the tokens the observation prints)",
        )
    })
}

fn string_field(object: &Map<String, Value>, field: &str) -> Result<String, RejectedCall> {
    match object.get(field) {
        Some(Value::String(text)) => Ok(text.clone()),
        Some(_) => Err(malformed(field, "must be a string")),
        None => Err(malformed(field, "is required")),
    }
}

fn malformed(field: &str, problem: &str) -> RejectedCall {
    RejectedCall {
        tool: String::new(),
        reason: RejectReason::Malformed,
        detail: format!("`{field}` {problem}"),
    }
}

fn own_unit(view: &PlayerView, id: u16) -> Result<&ViewUnit, RejectedCall> {
    let Some(unit) = view.own_units.iter().find(|unit| unit.id == id) else {
        return Err(RejectedCall {
            tool: String::new(),
            reason: RejectReason::UnknownOwnUnit,
            detail: format!("unit {id} is not in the observation"),
        });
    };

    if unit.hits == 0 {
        return Err(RejectedCall {
            tool: String::new(),
            reason: RejectReason::DeadUnit,
            detail: format!("unit {id} is destroyed"),
        });
    }

    Ok(unit)
}

fn ensure_mobile(unit: &ViewUnit) -> Result<(), RejectedCall> {
    use max_core::enums::unit_flags;

    if unit.flags & unit_flags::STATIONARY != 0 {
        return Err(RejectedCall {
            tool: String::new(),
            reason: RejectReason::UnitCannotMove,
            detail: format!("unit {} is stationary", unit.id),
        });
    }

    if unit.in_transit {
        return Err(RejectedCall {
            tool: String::new(),
            reason: RejectReason::UnitCannotMove,
            detail: format!("unit {} is in transit", unit.id),
        });
    }

    Ok(())
}

fn visible_enemy(view: &PlayerView, id: u16) -> Result<&ViewEnemyUnit, RejectedCall> {
    view.visible_units
        .iter()
        .find(|enemy| enemy.id == id)
        .ok_or_else(|| RejectedCall {
            tool: String::new(),
            reason: RejectReason::UnknownEnemy,
            detail: format!("enemy {id} is not visible to the slot"),
        })
}

fn in_bounds(cell: Point) -> bool {
    cell.x >= 0 && cell.y >= 0 && cell.x < MAP_WIDTH && cell.y < MAP_HEIGHT
}

#[cfg(test)]
#[path = "reply_tests.rs"]
mod tests;
