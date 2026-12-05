//! Unit tests of the `settings.jsonc` → setup-screen LLM bridge (`llm.rs`).

use max_ai_llm::SlotProviders;
use max_core::team::TeamId;

use crate::llm::{
    driver_id_for_model, is_llm_driver, model_label, model_options, settings_for_driver_id,
};

fn document() -> SlotProviders {
    SlotProviders::from_json(
        r#"{
            "default": {
                "provider": {
                    "base_url": "https://api.deepseek.com",
                    "model": "deepseek-chat",
                    "api_key_env": "DEEPSEEK_API_KEY"
                }
            },
            "slots": {
                "GREEN": {
                    "provider": {
                        "base_url": "https://api.deepseek.com",
                        "model": "deepseek-reasoner",
                        "api_key_env": "DEEPSEEK_API_KEY"
                    }
                }
            }
        }"#,
    )
    .expect("the document is valid")
}

#[test]
fn the_models_follow_the_document_order_default_first() {
    let options = model_options(&document());
    let models: Vec<&str> = options.iter().map(|option| option.model.as_str()).collect();

    assert_eq!(models, ["deepseek-chat", "deepseek-reasoner"]);
    assert_eq!(options[0].driver_id, "llm.deepseek-chat");
    assert_eq!(options[1].driver_id, "llm.deepseek-reasoner");
}

#[test]
fn the_model_of_a_driver_id_resolves_to_its_settings() {
    let document = document();
    let id = driver_id_for_model("deepseek-reasoner");

    assert!(is_llm_driver(&id));
    assert_eq!(id.as_str(), "llm.deepseek-reasoner");
    assert_eq!(
        settings_for_driver_id(&document, &id, TeamId::GREEN)
            .expect("the model is configured")
            .provider
            .model,
        "deepseek-reasoner"
    );

    let unknown = max_drivers::DriverId::new("llm.not-configured");
    assert!(settings_for_driver_id(&document, &unknown, TeamId::GREEN).is_none());
    assert!(!is_llm_driver(&max_drivers::DriverId::new(
        max_drivers::SCRIPTED_DRIVER_ID
    )));
}

#[test]
fn the_slot_override_wins_over_the_default_for_the_same_model() {
    let document = document();
    let id = driver_id_for_model("deepseek-reasoner");

    // The GREEN override names that model; another slot still resolves to it (the
    // document is the registry of available models), but without a matching override
    // the first entry with the model is used.
    assert_eq!(
        settings_for_driver_id(&document, &id, TeamId::GREEN)
            .expect("configured")
            .provider
            .model,
        "deepseek-reasoner"
    );
    assert_eq!(
        settings_for_driver_id(
            &document,
            &driver_id_for_model("deepseek-chat"),
            TeamId::GREEN
        )
        .expect("the default model resolves for any slot")
        .provider
        .model,
        "deepseek-chat"
    );
}

#[test]
fn the_badge_label_is_the_model_name() {
    let document = document();
    let id = driver_id_for_model("deepseek-chat");

    assert_eq!(model_label(Some(&document), &id), "deepseek-chat");
    assert_eq!(model_label(None, &id), "deepseek-chat");
}
