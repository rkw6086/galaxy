use galaxy_core::ui::appearance::Appearance;
use galaxy_core::ui::icons::{galaxy_brand_image, Icon};
use galaxyui::elements::{
    Align, ChildView, ClippedScrollStateHandle, ClippedScrollable, ConstrainedBox, Container,
    CornerRadius, CrossAxisAlignment, Expanded, Flex, ParentElement, Radius, ScrollbarWidth, Text,
};
use galaxyui::fonts::{Properties, Weight};
use galaxyui::keymap::{Context, FixedBinding};
use galaxyui::{
    AppContext, Element, Entity, FocusContext, SingletonEntity, TypedActionView, View, ViewContext,
    ViewHandle,
};
use settings::Setting as _;

use crate::settings::AISettings;
use crate::settings_view::{ProviderConnectionEditor, ProviderConnectionEvent};
use crate::view_components::action_button::{
    ActionButton, NakedTheme, PrimaryTheme, SecondaryTheme,
};

const NAVIGATION: &str = "ProviderOnboardingNavigation";
const EDITING: &str = "ProviderOnboardingEditing";

pub(super) fn init(app: &mut AppContext) {
    use galaxyui::keymap::macros::*;
    use ProviderOnboardingAction::{ActivateFocused, CycleFocus, Finish};
    app.register_fixed_bindings(
        [
            ("tab", CycleFocus),
            ("shift-tab", CycleFocus),
            ("enter", ActivateFocused),
            ("numpadenter", ActivateFocused),
            ("space", ActivateFocused),
            ("escape", Finish),
        ]
        .into_iter()
        .map(|(key, action)| FixedBinding::new(key, action, id!(NAVIGATION))),
    );
    app.register_fixed_bindings([FixedBinding::new(
        "escape",
        ProviderOnboardingAction::CancelProvider,
        id!(EDITING),
    )]);
}

pub(super) enum ProviderOnboardingEvent {
    Completed,
}

enum Step {
    Welcome,
    Provider(ViewHandle<ProviderConnectionEditor>),
    Ready,
}

#[derive(Clone, Debug)]
pub(super) enum ProviderOnboardingAction {
    Connect,
    Finish,
    CycleFocus,
    ActivateFocused,
    CancelProvider,
}

pub(super) struct ProviderOnboardingView {
    step: Step,
    saved_providers: Vec<String>,
    scroll: ClippedScrollStateHandle,
    connect: ViewHandle<ActionButton>,
    skip: ViewHandle<ActionButton>,
    add_another: ViewHandle<ActionButton>,
    finish: ViewHandle<ActionButton>,
}

impl ProviderOnboardingView {
    pub(super) fn new(ctx: &mut ViewContext<Self>) -> Self {
        Self {
            step: Step::Welcome,
            saved_providers: Vec::new(),
            scroll: Default::default(),
            connect: ctx.add_typed_action_view(|_| {
                ActionButton::new("Connect a provider", PrimaryTheme)
                    .on_click(|ctx| ctx.dispatch_typed_action(ProviderOnboardingAction::Connect))
            }),
            skip: ctx.add_typed_action_view(|_| {
                ActionButton::new("Skip for now", NakedTheme)
                    .on_click(|ctx| ctx.dispatch_typed_action(ProviderOnboardingAction::Finish))
            }),
            add_another: ctx.add_typed_action_view(|_| {
                ActionButton::new("Add another provider", SecondaryTheme)
                    .on_click(|ctx| ctx.dispatch_typed_action(ProviderOnboardingAction::Connect))
            }),
            finish: ctx.add_typed_action_view(|_| {
                ActionButton::new("Open Galaxy", PrimaryTheme)
                    .on_click(|ctx| ctx.dispatch_typed_action(ProviderOnboardingAction::Finish))
            }),
        }
    }

    fn show(&mut self, step: Step, ctx: &mut ViewContext<Self>) {
        self.step = step;
        self.scroll = ClippedScrollStateHandle::default();
        self.focus_primary(ctx);
        ctx.notify();
    }

    fn focus_primary(&self, ctx: &mut ViewContext<Self>) {
        match &self.step {
            Step::Welcome => ctx.focus(&self.connect),
            Step::Provider(editor) => ctx.focus(editor),
            Step::Ready => ctx.focus(&self.finish),
        }
    }

    fn edit_provider(&mut self, ctx: &mut ViewContext<Self>) {
        let editor = ctx.add_view(ProviderConnectionEditor::new_for_onboarding);
        ctx.subscribe_to_view(&editor, |me, sender, event, ctx| {
            if !matches!(&me.step, Step::Provider(current) if current == &sender) {
                return;
            }
            if let ProviderConnectionEvent::Saved(name) = event {
                // Bedrock has one connection. Keep the summary current if the user renamed it.
                let settings = AISettings::as_ref(ctx);
                let acp = settings.configured_acp_providers();
                me.saved_providers.retain(|prior| {
                    settings.bedrock_connection_name.value() == prior
                        || settings
                            .openai_providers
                            .value()
                            .iter()
                            .any(|p| &p.name == prior)
                        || acp.iter().any(|p| p.display_name() == *prior)
                });
                if !me.saved_providers.contains(name) {
                    me.saved_providers.push(name.clone());
                }
            }
            let step = if me.saved_providers.is_empty() {
                Step::Welcome
            } else {
                Step::Ready
            };
            me.show(step, ctx);
        });
        self.show(Step::Provider(editor), ctx);
    }

    fn heading(title: &'static str, appearance: &Appearance) -> Box<dyn Element> {
        Text::new(
            title,
            appearance.ui_font_family(),
            appearance.ui_font_size() + 16.,
        )
        .with_style(Properties::default().weight(Weight::Semibold))
        .with_color(appearance.theme().foreground().into())
        .finish()
    }

    fn description(text: &'static str, appearance: &Appearance) -> Box<dyn Element> {
        Text::new(
            text,
            appearance.ui_font_family(),
            appearance.ui_font_size() + 1.,
        )
        .with_color(
            appearance
                .theme()
                .main_text_color(appearance.theme().background())
                .into(),
        )
        .finish()
    }

    fn welcome(&self, appearance: &Appearance) -> Box<dyn Element> {
        let theme = appearance.theme();
        let surface = theme.surface_1();
        let mut features = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(18.);
        for (icon, title, detail) in [
            (Icon::Terminal, "Work in your shell", "Run commands in your terminal. Split a tab to keep a second shell alongside it."),
            (Icon::MessageChatSquare, "Work with an agent", "Connect a model provider to ask questions about your project or make changes together."),
            (Icon::Sliders, "Choose what the agent can do", "Use a profile to decide when Galaxy asks before running commands or editing files."),
        ] {
            let copy = Flex::column()
                .with_spacing(3.)
                .with_child(
                    Text::new(title, appearance.ui_font_family(), appearance.ui_font_size() + 1.)
                        .with_style(Properties::default().weight(Weight::Semibold))
                        .with_color(theme.main_text_color(surface).into())
                        .finish(),
                )
                .with_child(
                    Text::new(detail, appearance.ui_font_family(), appearance.ui_font_size())
                        .with_color(theme.sub_text_color(surface).into())
                        .finish(),
                )
                .finish();
            features = features.with_child(
                Flex::row()
                    .with_spacing(14.)
                    .with_child(
                        ConstrainedBox::new(icon.to_galaxyui_icon(theme.accent()).finish())
                            .with_width(20.)
                            .with_height(20.)
                            .finish(),
                    )
                    .with_child(Expanded::new(1., copy).finish())
                    .finish(),
            );
        }
        Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(20.)
            .with_child(
                Align::new(
                    ConstrainedBox::new(galaxy_brand_image().finish())
                        .with_width(60.)
                        .with_height(60.)
                        .finish(),
                )
                .left()
                .finish(),
            )
            .with_child(Self::heading("Welcome to Galaxy", appearance))
            .with_child(
                Container::new(features.finish())
                    .with_uniform_padding(20.)
                    .with_corner_radius(CornerRadius::with_all(Radius::Pixels(10.)))
                    .with_background(surface)
                    .finish(),
            )
            .with_child(
                Flex::row()
                    .with_spacing(10.)
                    .with_child(ChildView::new(&self.connect).finish())
                    .with_child(ChildView::new(&self.skip).finish())
                    .finish(),
            )
            .finish()
    }

    fn ready(&self, appearance: &Appearance) -> Box<dyn Element> {
        let theme = appearance.theme();
        let mut saved = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(8.);
        for name in &self.saved_providers {
            saved = saved.with_child(
                Flex::row()
                    .with_spacing(10.)
                    .with_cross_axis_alignment(CrossAxisAlignment::Center)
                    .with_child(
                        ConstrainedBox::new(Icon::Check.to_galaxyui_icon(theme.accent()).finish())
                            .with_width(16.)
                            .with_height(16.)
                            .finish(),
                    )
                    .with_child(
                        Expanded::new(
                            1.,
                            Text::new(
                                name.clone(),
                                appearance.ui_font_family(),
                                appearance.ui_font_size() + 1.,
                            )
                            .with_color(theme.foreground().into())
                            .finish(),
                        )
                        .finish(),
                    )
                    .finish(),
            );
        }
        Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(18.)
            .with_child(Self::heading("Provider setup complete", appearance))
            .with_child(saved.finish())
            .with_child(Self::description(
                "You can manage your connections and models in Settings → Providers.",
                appearance,
            ))
            .with_child(
                Flex::row()
                    .with_spacing(10.)
                    .with_child(ChildView::new(&self.finish).finish())
                    .with_child(ChildView::new(&self.add_another).finish())
                    .finish(),
            )
            .finish()
    }
}

impl Entity for ProviderOnboardingView {
    type Event = ProviderOnboardingEvent;
}

impl TypedActionView for ProviderOnboardingView {
    type Action = ProviderOnboardingAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        let (primary, secondary) = match self.step {
            Step::Welcome => (&self.connect, &self.skip),
            Step::Ready => (&self.finish, &self.add_another),
            Step::Provider(ref editor) => {
                if matches!(action, ProviderOnboardingAction::CancelProvider) {
                    editor.update(ctx, |editor, ctx| editor.cancel(ctx));
                }
                return;
            }
        };
        match action {
            ProviderOnboardingAction::Connect => self.edit_provider(ctx),
            ProviderOnboardingAction::Finish => ctx.emit(ProviderOnboardingEvent::Completed),
            ProviderOnboardingAction::CycleFocus => {
                ctx.focus(if primary.is_focused(ctx) {
                    secondary
                } else {
                    primary
                });
            }
            ProviderOnboardingAction::ActivateFocused => {
                if self.connect.is_focused(ctx) || self.add_another.is_focused(ctx) {
                    self.edit_provider(ctx);
                } else if self.finish.is_focused(ctx) || self.skip.is_focused(ctx) {
                    ctx.emit(ProviderOnboardingEvent::Completed);
                }
            }
            ProviderOnboardingAction::CancelProvider => {}
        }
    }
}

impl View for ProviderOnboardingView {
    fn ui_name() -> &'static str {
        "ProviderOnboardingView"
    }

    fn keymap_context(&self, _: &AppContext) -> Context {
        let mut context = Self::default_keymap_context();
        context
            .set
            .insert(if matches!(self.step, Step::Provider(_)) {
                EDITING
            } else {
                NAVIGATION
            });
        context
    }

    fn on_focus(&mut self, focus: &FocusContext, ctx: &mut ViewContext<Self>) {
        if focus.is_self_focused() {
            self.focus_primary(ctx);
        }
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();
        let (width, content) = match &self.step {
            Step::Welcome => (560., self.welcome(appearance)),
            Step::Provider(editor) => (
                760.,
                Flex::column()
                    .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
                    .with_spacing(22.)
                    .with_child(Self::heading("Connect a model provider", appearance))
                    .with_child(ChildView::new(editor).finish())
                    .finish(),
            ),
            Step::Ready => (560., self.ready(appearance)),
        };
        let content = Container::new(ConstrainedBox::new(content).with_width(width).finish())
            .with_horizontal_padding(24.)
            .with_vertical_padding(32.)
            .finish();
        Container::new(
            ClippedScrollable::vertical_centered(
                self.scroll.clone(),
                Align::new(content).finish(),
                ScrollbarWidth::Auto,
                theme.nonactive_ui_detail().into(),
                theme.active_ui_detail().into(),
                theme.background().into(),
            )
            .with_overlayed_scrollbar()
            .finish(),
        )
        .with_background(theme.background())
        .finish()
    }
}
