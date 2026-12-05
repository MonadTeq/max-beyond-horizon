//! Resolution of one reply: the call loop and the per-tool semantic checks.
//!
//! Split from `reply` under HR-2.2; behaviour-neutral.

use super::fields::{
    check_fields, ensure_mobile, in_bounds, int_field, own_unit, point_field, small_int,
    string_field, type_field, visible_enemy,
};
use super::*;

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
