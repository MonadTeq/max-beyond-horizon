//! LLM slot options — the bridge between `settings.jsonc` and the setup screen.
//!
//! `ai-plugin-design.md` §6.3 and N11: the provider/model/key configuration is a
//! `SlotProviders` document, and the setup screen offers the **models** of that
//! document on a `Computer` slot (right click: `builtin` → `plugin` → `llm.model` …).
//! The actual provider document stays in the application ([`crate::App`]), not in the
//! form: the form only carries the plain driver id and the display model, so
//! `GameSetupForm`/`Screen` keep their `Eq` and the golden frame path is untouched.
//!
//! At match start the host maps the stored `llm.<model>` id back to the slot settings
//! ([`settings_for_driver_id`]) and builds the adapter; an id with no configured
//! provider is refused and the slot keeps the port's own AI (the visible fallback of
//! §6.2), which is the same contract as an incompatible plugin.

use max_ai_llm::{model_driver_id, LlmSettings, SlotProviders};
use max_core::team::TeamId;
use max_drivers::DriverId;

/// Prefix of every model-specific LLM driver id (`llm.deepseek-chat`).
pub const LLM_DRIVER_PREFIX: &str = max_ai_llm::LLM_DRIVER_ID_PREFIX;

/// One model the `Players` screen offers, with the driver id it stores.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LlmModelOption {
    /// Driver id written into `LocalSetup::team_drivers` (`llm.deepseek-chat`).
    pub driver_id: String,
    /// Model name shown on the badge (`deepseek-chat`, §6.3).
    pub model: String,
}

/// The models of the `llm` section, in the order the right click cycles them.
pub fn model_options(providers: &SlotProviders) -> Vec<LlmModelOption> {
    providers
        .models()
        .into_iter()
        .map(|model| LlmModelOption {
            driver_id: model_driver_id(&model),
            model,
        })
        .collect()
}

/// The driver id of `model` (what [`LlmModelOption`] stores).
pub fn driver_id_for_model(model: &str) -> DriverId {
    DriverId::new(model_driver_id(model))
}

/// Whether `id` names the LLM adapter (the model is resolved against the document).
pub fn is_llm_driver(id: &DriverId) -> bool {
    id.as_str().starts_with(LLM_DRIVER_PREFIX)
}

/// The settings of the configured model behind `id` for `slot` (N11).
///
/// `None` — the id names a model the current `SlotProviders` document no longer
/// offers (a stale setup, an edited `settings.jsonc`): the host refuses the driver
/// and the slot falls back to the built-in AI instead of guessing a provider.
pub fn settings_for_driver_id(
    providers: &SlotProviders,
    id: &DriverId,
    slot: TeamId,
) -> Option<LlmSettings> {
    let model = providers
        .models()
        .into_iter()
        .find(|model| model_driver_id(model) == id.as_str())?;

    providers.settings_for_model_in_slot(&model, slot)
}

/// Human-readable label of an `llm.*` driver id: the model name when the document
/// still offers it, otherwise the id without the prefix (a stale setup).
pub fn model_label(providers: Option<&SlotProviders>, id: &DriverId) -> String {
    if let Some(providers) = providers {
        if let Some(model) = providers
            .models()
            .into_iter()
            .find(|model| model_driver_id(model) == id.as_str())
        {
            return model;
        }
    }

    id.as_str()
        .strip_prefix(LLM_DRIVER_PREFIX)
        .unwrap_or(id.as_str())
        .to_string()
}

#[cfg(test)]
#[path = "llm_tests.rs"]
mod tests;
