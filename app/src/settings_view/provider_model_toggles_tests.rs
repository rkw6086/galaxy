use super::{set_all_enabled, ModelEnabled, ToggleAllState};
#[cfg(not(target_family = "wasm"))]
use crate::ai::llms::merge_discovered_provider_models;
#[cfg(not(target_family = "wasm"))]
use crate::ai::provider::discovery::preserve_model_toggles;
#[cfg(not(target_family = "wasm"))]
use crate::settings::BedrockModelConfig;
use crate::settings::{OpenAIModelConfig, OpenAIProviderConfig, OpenAIProviderKind};

fn model(id: &str, enabled: bool) -> OpenAIModelConfig {
    OpenAIModelConfig {
        model_id: id.to_string(),
        display_name: id.to_string(),
        vision_supported: false,
        context_size: 200_000,
        max_input_tokens: None,
        default_context_size: None,
        max_output_tokens: None,
        provider: None,
        supports_system_messages: None,
        capability_overrides: std::collections::HashMap::new(),
        reasoning_efforts: Vec::new(),
        enabled,
    }
}

fn provider(name: &str, models: Vec<OpenAIModelConfig>) -> OpenAIProviderConfig {
    OpenAIProviderConfig {
        kind: OpenAIProviderKind::LiteLLM,
        enabled: true,
        name: name.to_string(),
        base_url: "https://example.test/v1".to_string(),
        api_key: None,
        project_id: None,
        location: None,
        models,
    }
}

#[test]
fn toggle_all_state_reports_on_off_and_mixed() {
    assert_eq!(
        ToggleAllState::from_enabled_flags([true, true]),
        ToggleAllState::AllOn
    );
    assert_eq!(
        ToggleAllState::from_enabled_flags([false, false]),
        ToggleAllState::AllOff
    );
    assert_eq!(
        ToggleAllState::from_enabled_flags([true, false, true]),
        ToggleAllState::Mixed
    );
    assert_eq!(
        ToggleAllState::from_enabled_flags([]),
        ToggleAllState::Empty
    );
    assert_eq!(ToggleAllState::AllOn.next_enabled(), Some(false));
    assert_eq!(ToggleAllState::AllOff.next_enabled(), Some(true));
    assert_eq!(ToggleAllState::Mixed.next_enabled(), Some(true));
    assert_eq!(ToggleAllState::Empty.next_enabled(), None);
    assert_eq!(ToggleAllState::Mixed.label(), "Some models on");
}

#[test]
fn toggle_all_changes_every_model_in_one_pass() {
    let mut models = vec![model("alpha", true), model("beta", false)];
    assert!(set_all_enabled(&mut models, true));
    assert!(models.iter().all(ModelEnabled::enabled));
    assert!(set_all_enabled(&mut models, false));
    assert!(models.iter().all(|model| !model.enabled));
    assert!(!set_all_enabled(&mut models, false));
}

#[test]
fn toggle_all_on_one_provider_leaves_another_unchanged() {
    let mut providers = [
        provider("alpha", vec![model("a1", true), model("a2", true)]),
        provider("beta", vec![model("b1", true), model("b2", false)]),
    ];
    set_all_enabled(&mut providers[0].models, false);
    assert!(providers[0].models.iter().all(|model| !model.enabled));
    assert!(providers[1].models[0].enabled);
    assert!(!providers[1].models[1].enabled);
}

#[cfg(not(target_family = "wasm"))]
#[test]
fn refresh_merge_keeps_saved_on_off_choices() {
    let existing = vec![model("kept-on", true), model("kept-off", false)];
    let discovered = vec![
        model("kept-on", true),
        model("kept-off", true),
        model("new", true),
    ];
    let merged = merge_discovered_provider_models(&existing, discovered);
    let enabled = |id: &str| {
        merged
            .iter()
            .find(|model| model.model_id == id)
            .map(|model| model.enabled)
    };
    assert_eq!(enabled("kept-on"), Some(true));
    assert_eq!(enabled("kept-off"), Some(false));
    assert_eq!(enabled("new"), Some(true));
}

#[cfg(not(target_family = "wasm"))]
#[test]
fn bedrock_refresh_keeps_saved_on_off_choices() {
    let existing = vec![
        BedrockModelConfig {
            model_id: "kept-on".to_string(),
            display_name: "Kept on".to_string(),
            enabled: true,
            ..Default::default()
        },
        BedrockModelConfig {
            model_id: "kept-off".to_string(),
            display_name: "Kept off".to_string(),
            enabled: false,
            ..Default::default()
        },
    ];
    let discovered = vec![
        BedrockModelConfig {
            model_id: "kept-on".to_string(),
            display_name: "AWS on".to_string(),
            enabled: true,
            ..Default::default()
        },
        BedrockModelConfig {
            model_id: "kept-off".to_string(),
            display_name: "AWS off".to_string(),
            enabled: true,
            ..Default::default()
        },
        BedrockModelConfig {
            model_id: "new".to_string(),
            display_name: "New".to_string(),
            enabled: true,
            ..Default::default()
        },
    ];
    let merged = preserve_model_toggles(&existing, discovered);
    let enabled = |id: &str| {
        merged
            .iter()
            .find(|model| model.model_id == id)
            .map(|model| model.enabled)
    };
    assert_eq!(enabled("kept-on"), Some(true));
    assert_eq!(enabled("kept-off"), Some(false));
    assert_eq!(enabled("new"), Some(true));
}

#[test]
fn configured_providers_are_listed_and_an_empty_page_has_no_connections() {
    let configured = provider("Example Gateway", vec![model("alpha", true)]);
    assert!(super::openai_provider_is_configured(&configured));
    assert!(!super::openai_provider_is_configured(&provider(
        "   ",
        vec![model("alpha", true)]
    )));
    let mut legacy_disabled = provider("Example Gateway", vec![model("alpha", false)]);
    legacy_disabled.enabled = false;
    assert!(super::openai_provider_is_configured(&legacy_disabled));
    assert!(!super::bedrock_connection_is_configured(0));
    assert!(super::bedrock_connection_is_configured(2));
    assert!(super::providers_page_is_empty(0, 0, 0));
    assert!(!super::providers_page_is_empty(1, 0, 0));
    assert!(!super::providers_page_is_empty(0, 1, 0));
    assert!(!super::providers_page_is_empty(0, 0, 1));
}

#[test]
fn anthropic_connections_split_into_subscription_and_api_key() {
    let mut subscription = provider("Claude", vec![model("claude", true)]);
    subscription.kind = OpenAIProviderKind::Anthropic;
    subscription.api_key = Some("galaxy-claude-oauth:example".to_string());
    assert!(super::anthropic_connection_is_subscription(&subscription));

    let mut api = provider("Anthropic", vec![model("claude", true)]);
    api.kind = OpenAIProviderKind::Anthropic;
    api.api_key = Some("sk-ant-api-example".to_string());
    assert!(!super::anthropic_connection_is_subscription(&api));
}
