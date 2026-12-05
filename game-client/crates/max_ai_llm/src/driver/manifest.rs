//! Driver manifest and stable driver ids.
//!
//! Split from `driver` under HR-2.2; behaviour-neutral.

use super::*;

/// The manifest of an LLM driver (§6.2).
pub fn llm_manifest(id: &str, name: &str) -> DriverManifest {
    DriverManifest {
        id: id.to_string(),
        name: name.to_string(),
        version: LLM_DRIVER_VERSION.to_string(),
        api_min: DRIVER_API_VERSION,
        api_max: DRIVER_API_VERSION,
        kind: DriverKind::Llm,
        fairness: Fairness::Fair,
        capabilities: DriverCaps {
            phases: vec![
                DriverPhase::MatchStart,
                DriverPhase::TurnStart,
                DriverPhase::TurnTick,
                DriverPhase::TurnEnd,
            ],
            commands: vec![
                max_core::input::PacketKind::OrderUnit,
                max_core::input::PacketKind::FinishedTurn,
                max_core::input::PacketKind::Chat,
            ],
            max_orders_per_turn: 32,
        },
    }
}

/// The stable driver id of a model: `deepseek-chat` → `llm.deepseek-chat`.
///
/// The setup screen stores this id in `LocalSetup::team_drivers`, and the host
/// resolves the slot settings through [`crate::SlotProviders`] (N11); the badge
/// names the model itself (`ai-plugin-design.md` §6.3).
pub fn model_driver_id(model: &str) -> String {
    format!("{LLM_DRIVER_ID_PREFIX}{}", model_id(model))
}

/// [`model_driver_id`] with the slot suffix the host needs for two slots on the same
/// model (`llm.deepseek-chat.green`).
pub fn slot_driver_id(model: &str, slot: TeamId) -> String {
    let suffix = crate::config::slot_name(slot)
        .map(|name| name.to_ascii_lowercase())
        .unwrap_or_else(|| slot.0.to_string());

    format!("{}.{suffix}", model_driver_id(model))
}

/// `deepseek-chat` → `deepseek-chat`, `some/model:tag` → `some-model-tag` (a driver id
/// must survive `DriverHost`'s duplicate check, so it stays a plain token).
fn model_id(model: &str) -> String {
    let mut id = String::with_capacity(model.len());

    for character in model.chars() {
        if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
            id.push(character);
        } else {
            id.push('-');
        }
    }

    if id.is_empty() {
        LLM_DRIVER_ID.to_string()
    } else {
        id
    }
}

/// The tool names the driver prompts with (diagnostics/tests).
pub fn tool_names() -> Vec<&'static str> {
    tools::TOOL_NAMES.to_vec()
}
