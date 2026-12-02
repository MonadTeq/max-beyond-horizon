//! Unit tests of the slot/provider configuration (N11) and the budget documents.

use std::time::Duration;

use max_core::team::TeamId;
use max_drivers::DriverConfig;

use crate::config::{
    slot_by_name, slot_name, LlmMode, LlmSettings, PromptSettings, ProviderConfig, ReasoningEffort,
    SlotProviders, TokenBudgetConfig,
};

#[test]
fn the_defaults_are_the_owner_decisions() {
    let provider = ProviderConfig::default();

    assert_eq!(provider.base_url, crate::config::DEFAULT_BASE_URL);
    assert_eq!(provider.model, crate::config::DEFAULT_MODEL);
    assert_eq!(
        provider.temperature, 0.0,
        "§5.3: temperature 0 so a retry asks the same question"
    );
    assert_eq!(provider.attempts(), 3);
    assert_eq!(
        provider.endpoint(),
        "https://api.deepseek.com/v1/chat/completions"
    );
    assert_eq!(provider.timeout(), Duration::from_millis(8_000));

    let settings = LlmSettings::default();

    assert_eq!(settings.mode, LlmMode::TurnBased);
    assert_eq!(settings.prompt.max_input_tokens, 8_192);
    assert_eq!(settings.prompt.map_window_radius, 24);
    assert_eq!(
        settings.max_chat_per_turn, 2,
        "owner decision: chat is allowed"
    );
    assert!(settings.allow_chat);
}

#[test]
fn the_endpoint_does_not_double_the_slash() {
    let provider = ProviderConfig {
        base_url: "http://127.0.0.1:8080/v1/".to_string(),
        ..ProviderConfig::default()
    };

    assert_eq!(
        provider.endpoint(),
        "http://127.0.0.1:8080/v1/chat/completions"
    );
}

#[test]
fn the_key_is_redacted_in_debug() {
    let provider = ProviderConfig {
        api_key: "sk-very-secret".to_string(),
        ..ProviderConfig::default()
    };
    let text = format!("{provider:?}");

    assert!(
        !text.contains("sk-very-secret"),
        "the key must not leak: {text}"
    );
    assert!(text.contains("<redacted>"));
}

#[test]
fn the_key_falls_back_to_the_environment() {
    let name = "MAX_AI_LLM_TEST_KEY_CONFIG";
    std::env::set_var(name, "from-env");

    let provider = ProviderConfig {
        api_key: String::new(),
        api_key_env: Some(name.to_string()),
        ..ProviderConfig::default()
    };

    assert_eq!(provider.resolve_key().as_deref(), Some("from-env"));

    std::env::remove_var(name);

    assert_eq!(provider.resolve_key(), None, "an unset variable is no key");
}

#[test]
fn an_empty_document_is_the_default_document() {
    let settings = LlmSettings::from_json("  ").expect("an empty document is valid");

    assert_eq!(settings, LlmSettings::default());
}

#[test]
fn the_slot_settings_round_trip_through_driver_config() {
    let settings = LlmSettings {
        provider: ProviderConfig {
            base_url: "http://127.0.0.1:9/v1".to_string(),
            model: "test-model".to_string(),
            ..ProviderConfig::default()
        },
        prompt: PromptSettings {
            max_input_tokens: 1234,
            ..PromptSettings::default()
        },
        budget: TokenBudgetConfig {
            max_calls_per_match: 7,
            ..TokenBudgetConfig::default()
        },
        mode: LlmMode::RealTime,
        ..LlmSettings::default()
    };

    let config = DriverConfig {
        settings: settings.to_json(),
        ..DriverConfig::for_slot(TeamId::GREEN)
    };
    let parsed = LlmSettings::from_driver_config(&config).expect("the settings parse back");

    assert_eq!(parsed, settings);
}

#[test]
fn a_slot_may_play_its_own_model_and_key_n11() {
    let document = SlotProviders::from_json(
        r#"{
            "default": {
                "provider": {"base_url": "http://127.0.0.1:9/v1", "model": "default-model"}
            },
            "slots": {
                "RED": {"provider": {"base_url": "http://127.0.0.1:9/v1", "model": "red-model", "api_key": "red-key"}},
                "GREEN": {"provider": {"base_url": "http://127.0.0.1:8/v1", "model": "green-model", "api_key": "green-key"}}
            }
        }"#,
    )
    .expect("the per-slot document is valid");

    assert_eq!(document.model_for(TeamId::RED), "red-model");
    assert_eq!(document.model_for(TeamId::GREEN), "green-model");
    assert_eq!(document.model_for(TeamId::BLUE), "default-model");
    assert_eq!(
        document
            .for_slot(TeamId::RED)
            .provider
            .resolve_key()
            .as_deref(),
        Some("red-key")
    );

    let green: LlmSettings = serde_json::from_str(
        &document
            .settings_json_for(TeamId::GREEN)
            .expect("serializable"),
    )
    .expect("round trip");

    assert_eq!(green.provider.model, "green-model");
    assert_eq!(green.provider.base_url, "http://127.0.0.1:8/v1");
}

#[test]
fn an_unknown_slot_name_is_refused() {
    let error = SlotProviders::from_json(
        r#"{"slots": {"PURPLE": {"provider": {"base_url": "http://x/v1", "model": "m"}}}}"#,
    )
    .expect_err("PURPLE is not a playable slot");

    assert!(matches!(error, crate::config::ConfigError::UnknownSlot(name) if name == "PURPLE"));
}

#[test]
fn an_empty_base_url_or_model_is_refused() {
    let no_url = LlmSettings::from_json(r#"{"provider": {"base_url": "", "model": "m"}}"#)
        .expect_err("the endpoint is required");
    assert!(matches!(no_url, crate::config::ConfigError::Invalid(_)));

    let no_model =
        LlmSettings::from_json(r#"{"provider": {"base_url": "http://x/v1", "model": ""}}"#)
            .expect_err("the model is required (N11)");
    assert!(matches!(no_model, crate::config::ConfigError::Invalid(_)));

    let bad_scheme =
        LlmSettings::from_json(r#"{"provider": {"base_url": "ftp://x/v1", "model": "m"}}"#)
            .expect_err("only http/https");
    assert!(matches!(bad_scheme, crate::config::ConfigError::Invalid(_)));
}

#[test]
fn an_https_endpoint_is_flagged_for_the_transport_decision() {
    let https = LlmSettings::default();

    assert!(https.requires_tls());

    let http = LlmSettings {
        provider: ProviderConfig {
            base_url: "http://127.0.0.1:9/v1".to_string(),
            ..ProviderConfig::default()
        },
        ..LlmSettings::default()
    };

    assert!(!http.requires_tls());
}

#[test]
fn the_slot_names_cover_the_four_playable_teams() {
    for slot in [TeamId(0), TeamId(1), TeamId(2), TeamId(3)] {
        let name = slot_name(slot).expect("a playable slot has a name");

        assert_eq!(slot_by_name(name), Some(slot));
    }

    assert_eq!(
        slot_name(TeamId(4)),
        None,
        "the alien slot has no LLM provider"
    );
    assert_eq!(
        slot_by_name("red"),
        None,
        "names are canonical, not case-folded"
    );
}

/// The reasoning mode of the owner decision 2026-12-02 is per slot and off by
/// default; its limits parse from the same document as the other budgets.
#[test]
fn the_reasoning_mode_is_per_slot_and_off_by_default() {
    let provider = ProviderConfig::default();

    assert!(!provider.show_reasoning, "thinking costs tokens: opt in");
    assert_eq!(provider.reasoning_effort, ReasoningEffort::Low);
    assert_eq!(
        TokenBudgetConfig::default().max_reasoning_tokens_per_turn,
        crate::config::DEFAULT_MAX_REASONING_TOKENS_PER_TURN
    );

    let settings = LlmSettings::from_json(
        r#"{
            "provider": {
                "base_url": "http://127.0.0.1:9/v1",
                "model": "deepseek-reasoner",
                "show_reasoning": true,
                "reasoning_effort": "high"
            },
            "budget": {"max_reasoning_tokens_per_turn": 256}
        }"#,
    )
    .expect("the reasoning document is valid");

    assert!(settings.provider.show_reasoning);
    assert_eq!(settings.provider.reasoning_effort, ReasoningEffort::High);
    assert_eq!(settings.budget.max_reasoning_tokens_per_turn, 256);
    assert_eq!(settings.provider.reasoning_effort.as_str(), "high");
    assert_eq!(ReasoningEffort::Low.as_str(), "low");
}
