use pathfinder_color::ColorU;

use super::modal_theme_colors;
use crate::themes::theme::{GalaxyThemeConfig, ThemeKind};

fn luminance(color: ColorU) -> u32 {
    u32::from(color.r) + u32::from(color.g) + u32::from(color.b)
}

#[test]
fn dark_theme_modal_colors_follow_theme_surface_and_foreground() {
    let theme = GalaxyThemeConfig::new().theme(&ThemeKind::GalaxyDark);
    let (surface, text) = modal_theme_colors(&theme);
    assert_eq!(surface, theme.surface_2());
    assert_eq!(text, theme.active_ui_text_color().into_solid());
    assert!(
        luminance(text) > luminance(surface.into_solid()),
        "dark theme modal text should be lighter than the surface"
    );
}

#[test]
fn light_theme_modal_colors_follow_theme_surface_and_foreground() {
    let theme = GalaxyThemeConfig::new().theme(&ThemeKind::GalaxyDay);
    let (surface, text) = modal_theme_colors(&theme);
    assert_eq!(surface, theme.surface_2());
    assert_eq!(text, theme.active_ui_text_color().into_solid());
    assert!(
        luminance(text) < luminance(surface.into_solid()),
        "light theme modal text should be darker than the surface"
    );
}
