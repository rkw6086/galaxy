use pathfinder_color::ColorU;

use super::{
    discover_step_primary_button, provider_setup_theme_colors, should_show_primary_button,
    DiscoveryState, ProviderSetupProviderType, ProviderSetupStep, PROVIDER_TYPE_OPTIONS,
};
use crate::themes::theme::{GalaxyThemeConfig, ThemeKind};

fn luminance(color: ColorU) -> u32 {
    u32::from(color.r) + u32::from(color.g) + u32::from(color.b)
}

fn all_provider_types() -> impl Iterator<Item = ProviderSetupProviderType> {
    PROVIDER_TYPE_OPTIONS.iter().map(|(kind, _, _)| *kind)
}

#[test]
fn successful_test_shows_enabled_finish_for_every_provider_type() {
    for provider_type in all_provider_types() {
        let button =
            discover_step_primary_button(&DiscoveryState::Succeeded, provider_type, true, true);
        assert_eq!(button.label, "Finish", "{provider_type:?}");
        assert!(!button.disabled, "{provider_type:?}");
        assert!(button.visible, "{provider_type:?}");
        assert!(should_show_primary_button(
            ProviderSetupStep::Discover,
            &DiscoveryState::Succeeded
        ));
    }
}

#[test]
fn failed_test_shows_retry_and_does_not_offer_finish() {
    for provider_type in all_provider_types() {
        let button = discover_step_primary_button(
            &DiscoveryState::Failed("connection refused".to_string()),
            provider_type,
            false,
            true,
        );
        assert_eq!(button.label, "Retry", "{provider_type:?}");
        assert_ne!(button.label, "Finish", "{provider_type:?}");
        assert!(!button.disabled, "{provider_type:?}");
        assert!(button.visible, "{provider_type:?}");
        assert!(should_show_primary_button(
            ProviderSetupStep::Discover,
            &DiscoveryState::Failed("connection refused".to_string())
        ));
    }
}

#[test]
fn loading_test_hides_the_primary_button() {
    let button = discover_step_primary_button(
        &DiscoveryState::Loading,
        ProviderSetupProviderType::OpenAI,
        false,
        true,
    );
    assert_eq!(button.label, "Testing...");
    assert!(button.disabled);
    assert!(!button.visible);
    assert!(!should_show_primary_button(
        ProviderSetupStep::Discover,
        &DiscoveryState::Loading
    ));
}

#[test]
fn edit_flow_uses_the_same_finish_button_after_a_successful_test() {
    // Edit reuses the Add provider modal and lands on Test after Configure.
    // A successful re-test must still expose Finish so the edited provider can save.
    let button = discover_step_primary_button(
        &DiscoveryState::Succeeded,
        ProviderSetupProviderType::ClaudeSubscription,
        true,
        true,
    );
    assert_eq!(button.label, "Finish");
    assert!(!button.disabled);
    assert!(button.visible);
    assert!(should_show_primary_button(
        ProviderSetupStep::Discover,
        &DiscoveryState::Succeeded
    ));
    assert!(should_show_primary_button(
        ProviderSetupStep::Configure,
        &DiscoveryState::Idle
    ));
}

#[test]
fn configure_and_provider_steps_keep_the_primary_button_visible() {
    assert!(should_show_primary_button(
        ProviderSetupStep::ProviderType,
        &DiscoveryState::Idle
    ));
    assert!(should_show_primary_button(
        ProviderSetupStep::Configure,
        &DiscoveryState::Idle
    ));
}

#[test]
fn dark_theme_modal_uses_light_text_on_theme_surface() {
    let theme = GalaxyThemeConfig::new().theme(&ThemeKind::GalaxyDark);
    let colors = provider_setup_theme_colors(&theme);
    assert_eq!(colors.surface, theme.surface_2());
    assert_eq!(colors.title, theme.active_ui_text_color().into_solid());
    assert_eq!(colors.body, theme.active_ui_text_color().into_solid());
    assert_eq!(colors.muted, theme.nonactive_ui_text_color().into_solid());
    assert!(
        luminance(colors.title) > luminance(colors.surface.into_solid()),
        "dark theme text should be lighter than the modal surface"
    );
}

#[test]
fn light_theme_modal_uses_dark_text_on_theme_surface() {
    let theme = GalaxyThemeConfig::new().theme(&ThemeKind::GalaxyDay);
    let colors = provider_setup_theme_colors(&theme);
    assert_eq!(colors.surface, theme.surface_2());
    assert_eq!(colors.title, theme.active_ui_text_color().into_solid());
    assert_eq!(colors.body, theme.active_ui_text_color().into_solid());
    assert_eq!(colors.muted, theme.nonactive_ui_text_color().into_solid());
    assert!(
        luminance(colors.title) < luminance(colors.surface.into_solid()),
        "light theme text should be darker than the modal surface"
    );
}
