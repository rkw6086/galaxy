use std::borrow::Cow;

use galaxy_core::ui::appearance::Appearance;
use galaxy_core::ui::icons::galaxy_brand_image;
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
use crate::util::bindings::keybinding_name_to_display_string;
use crate::view_components::action_button::{ActionButton, PrimaryTheme, SecondaryTheme};
use crate::workspace::view::TOGGLE_COMMAND_PALETTE_KEYBINDING_NAME;

const NAVIGATION: &str = "ProviderOnboardingNavigation";
const EDITING: &str = "ProviderOnboardingEditing";

struct Lesson {
    title: &'static str,
    instructions: [(&'static str, &'static str); 3],
}

// These actions are named as they appear in the workspace's Command Palette and Settings.
const LESSONS: &[Lesson] = &[
    Lesson {
        title: "Run your first terminal command",
        instructions: [
            ("Open a terminal tab", "In the Command Palette, search for New Terminal Tab and select it."),
            ("Run a command", "At the shell prompt, type echo Galaxy and press Enter."),
            ("Read the output", "Find Galaxy on its own line in the command’s output. You can type another command at the prompt."),
        ],
    },
    Lesson {
        title: "Work in two panes",
        instructions: [
            ("Split your terminal", "Click a terminal pane. Open the Command Palette and choose Split pane right."),
            ("Choose the active pane", "Click your original terminal pane. Type echo first pane and press Enter. Its output stays on that side."),
            ("Switch between tasks", "Choose New Terminal Tab for a separate task. Select the original tab to return to the split layout."),
        ],
    },
    Lesson {
        title: "Set up an agent profile",
        instructions: [
            ("Open your profile", "Go to Settings → Profiles and open the profile you want to use."),
            ("Choose the model", "Under Base model, select a model you enabled in Settings → Providers."),
            ("Choose its permissions", "Under Permission mode, choose Ask First to review actions that need approval."),
        ],
    },
    Lesson {
        title: "Start your first chat",
        instructions: [
            ("Open an agent tab", "Once a provider and model are enabled, choose New Agent Tab in the Command Palette."),
            ("Ask a question", "In the chat input, type “What files are in this project?” and send the message."),
            ("Follow the work", "Read the response and any requested actions in the conversation. Send a follow-up in the same chat to keep its context."),
        ],
    },
];

pub(super) fn init(app: &mut AppContext) {
    use galaxyui::keymap::macros::*;
    use ProviderOnboardingAction::{ActivateFocused, Back, CycleFocus, ToggleMusic};
    app.register_fixed_bindings(
        [
            ("tab", CycleFocus { backwards: false }),
            ("shift-tab", CycleFocus { backwards: true }),
            ("enter", ActivateFocused),
            ("numpadenter", ActivateFocused),
            ("space", ActivateFocused),
            ("escape", Back),
        ]
        .into_iter()
        .map(|(key, action)| FixedBinding::new(key, action, id!(NAVIGATION))),
    );
    app.register_fixed_bindings([
        FixedBinding::new("escape", Back, id!(EDITING)),
        FixedBinding::new("ctrl-alt-m", ToggleMusic, id!(EDITING)),
        FixedBinding::new("ctrl-alt-m", ToggleMusic, id!(NAVIGATION)),
    ]);
}

pub(super) enum ProviderOnboardingEvent {
    ContinueWithoutIntro,
    ToggleMusic,
    Completed,
}

enum Step {
    OpeningIntro,
    IntroFallback,
    Providers,
    Editor(ViewHandle<ProviderConnectionEditor>),
    Lesson(usize),
}

#[derive(Clone, Copy)]
enum Button {
    ContinueWithoutIntro,
    FallbackNext,
    Connect,
    AddAnother,
    SkipProvider,
    Next,
    Back,
    OpenWorkspace,
}

impl Button {
    fn label(self) -> &'static str {
        match self {
            Self::ContinueWithoutIntro => "Continue to guide",
            Self::FallbackNext | Self::Next => "Next",
            Self::Connect => "Connect a provider",
            Self::AddAnother => "Add another provider",
            Self::SkipProvider => "Skip provider setup",
            Self::Back => "Back",
            Self::OpenWorkspace => "Open workspace",
        }
    }
}

#[derive(Clone, Debug)]
pub(super) enum ProviderOnboardingAction {
    Primary,
    Secondary,
    Back,
    CycleFocus { backwards: bool },
    ActivateFocused,
    ToggleMusic,
}

pub(super) struct ProviderOnboardingView {
    step: Step,
    saved_providers: Vec<String>,
    scroll: ClippedScrollStateHandle,
    primary: ViewHandle<ActionButton>,
    secondary: ViewHandle<ActionButton>,
    music: ViewHandle<ActionButton>,
}

impl ProviderOnboardingView {
    pub(super) fn new(ctx: &mut ViewContext<Self>) -> Self {
        Self {
            step: Step::Providers,
            saved_providers: Vec::new(),
            scroll: Default::default(),
            primary: ctx.add_typed_action_view(|_| {
                ActionButton::new(Button::Connect.label(), PrimaryTheme)
                    .on_click(|ctx| ctx.dispatch_typed_action(ProviderOnboardingAction::Primary))
            }),
            secondary: ctx.add_typed_action_view(|_| {
                ActionButton::new(Button::SkipProvider.label(), SecondaryTheme)
                    .on_click(|ctx| ctx.dispatch_typed_action(ProviderOnboardingAction::Secondary))
            }),
            music: ctx.add_typed_action_view(|_| {
                ActionButton::new("Mute music", SecondaryTheme)
                    .with_tooltip("Toggle tutorial music (Ctrl+Alt+M)")
                    .on_click(|ctx| {
                        ctx.dispatch_typed_action(ProviderOnboardingAction::ToggleMusic)
                    })
            }),
        }
    }

    pub(super) fn show_intro_pending(&mut self, ctx: &mut ViewContext<Self>) {
        self.show(Step::OpeningIntro, ctx);
    }

    pub(super) fn show_intro_fallback(&mut self, ctx: &mut ViewContext<Self>) {
        self.show(Step::IntroFallback, ctx);
    }

    pub(super) fn start_guide(&mut self, ctx: &mut ViewContext<Self>) {
        self.show(Step::Providers, ctx);
    }

    pub(super) fn set_music_enabled(&mut self, enabled: bool, ctx: &mut ViewContext<Self>) {
        self.music.update(ctx, |control, ctx| {
            control.set_label(if enabled { "Mute music" } else { "Play music" }, ctx);
        });
    }

    fn shows_music_control(&self) -> bool {
        cfg!(feature = "gui")
            && matches!(
                self.step,
                Step::Providers | Step::Editor(_) | Step::Lesson(_)
            )
    }

    fn buttons(&self) -> Option<(Button, Option<Button>)> {
        match self.step {
            Step::OpeningIntro => Some((Button::ContinueWithoutIntro, None)),
            Step::IntroFallback => Some((Button::FallbackNext, None)),
            Step::Editor(_) => None,
            Step::Providers if self.saved_providers.is_empty() => {
                Some((Button::Connect, Some(Button::SkipProvider)))
            }
            Step::Providers => Some((Button::Next, Some(Button::AddAnother))),
            Step::Lesson(index) if index + 1 == LESSONS.len() => {
                Some((Button::OpenWorkspace, Some(Button::Back)))
            }
            Step::Lesson(_) => Some((Button::Next, Some(Button::Back))),
        }
    }

    fn show(&mut self, step: Step, ctx: &mut ViewContext<Self>) {
        self.step = step;
        self.scroll = ClippedScrollStateHandle::default();
        if let Some((primary, secondary)) = self.buttons() {
            self.primary
                .update(ctx, |control, ctx| control.set_label(primary.label(), ctx));
            if let Some(secondary) = secondary {
                self.secondary.update(ctx, |control, ctx| {
                    control.set_label(secondary.label(), ctx)
                });
            }
        }
        self.focus_primary(ctx);
        ctx.notify();
    }

    fn focus_primary(&self, ctx: &mut ViewContext<Self>) {
        if let Step::Editor(editor) = &self.step {
            ctx.focus(editor);
        } else {
            ctx.focus(&self.primary);
        }
    }

    fn back(&mut self, ctx: &mut ViewContext<Self>) {
        match &self.step {
            Step::Lesson(0) => self.start_guide(ctx),
            Step::Lesson(index) => self.show(Step::Lesson(index - 1), ctx),
            Step::Editor(editor) => editor.update(ctx, |editor, ctx| editor.cancel(ctx)),
            Step::OpeningIntro | Step::IntroFallback | Step::Providers => {}
        }
    }

    fn activate(&mut self, button: Button, ctx: &mut ViewContext<Self>) {
        match button {
            Button::ContinueWithoutIntro | Button::FallbackNext => {
                ctx.emit(ProviderOnboardingEvent::ContinueWithoutIntro);
            }
            Button::Connect | Button::AddAnother => self.edit_provider(ctx),
            Button::SkipProvider => self.show(Step::Lesson(0), ctx),
            Button::Next => {
                let next = match self.step {
                    Step::Lesson(index) => index + 1,
                    _ => 0,
                };
                self.show(Step::Lesson(next), ctx);
            }
            Button::Back => self.back(ctx),
            Button::OpenWorkspace => ctx.emit(ProviderOnboardingEvent::Completed),
        }
    }

    fn edit_provider(&mut self, ctx: &mut ViewContext<Self>) {
        let editor = ctx.add_view(ProviderConnectionEditor::new_for_onboarding);
        ctx.subscribe_to_view(&editor, |me, sender, event, ctx| {
            if !matches!(&me.step, Step::Editor(current) if current == &sender) {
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
            me.start_guide(ctx);
        });
        self.show(Step::Editor(editor), ctx);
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

    fn description(
        text: impl Into<Cow<'static, str>>,
        appearance: &Appearance,
    ) -> Box<dyn Element> {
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

    fn instructions(
        instructions: &[(&'static str, &'static str)],
        appearance: &Appearance,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        let surface = theme.surface_1();
        let mut list = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(18.);
        for (index, &(title, detail)) in instructions.iter().enumerate() {
            let number = Text::new(
                format!("{}.", index + 1),
                appearance.ui_font_family(),
                appearance.ui_font_size() + 1.,
            )
            .with_style(Properties::default().weight(Weight::Semibold))
            .with_color(theme.main_text_color(surface).into())
            .finish();
            let copy = Flex::column()
                .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
                .with_spacing(4.)
                .with_child(
                    Text::new(
                        title,
                        appearance.ui_font_family(),
                        appearance.ui_font_size() + 1.,
                    )
                    .with_style(Properties::default().weight(Weight::Semibold))
                    .with_color(theme.main_text_color(surface).into())
                    .finish(),
                )
                .with_child(
                    Text::new(
                        detail,
                        appearance.ui_font_family(),
                        appearance.ui_font_size(),
                    )
                    .with_color(theme.sub_text_color(surface).into())
                    .finish(),
                )
                .finish();
            list.add_child(
                Flex::row()
                    .with_cross_axis_alignment(CrossAxisAlignment::Start)
                    .with_spacing(14.)
                    .with_child(number)
                    .with_child(Expanded::new(1., copy).finish())
                    .finish(),
            );
        }
        Container::new(list.finish())
            .with_uniform_padding(20.)
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(10.)))
            .with_background(surface)
            .finish()
    }

    fn page(&self, app: &AppContext, appearance: &Appearance) -> Box<dyn Element> {
        let mut page = Flex::column()
            .with_spacing(18.)
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch);
        let page_number = match self.step {
            Step::Providers | Step::Editor(_) => Some(1),
            Step::Lesson(index) => Some(index + 2),
            _ => None,
        };
        if let Some(number) = page_number {
            page.add_child(Self::description(
                format!("Getting started · {} of {}", number, LESSONS.len() + 1),
                appearance,
            ));
        }
        match &self.step {
            Step::OpeningIntro => page.add_child(Self::heading("Opening Galaxy…", appearance)),
            Step::IntroFallback => {
                page.add_child(
                    Align::new(
                        ConstrainedBox::new(galaxy_brand_image().finish())
                            .with_width(92.)
                            .with_height(92.)
                            .finish(),
                    )
                    .left()
                    .finish(),
                );
                page.add_child(Self::heading("Galaxy", appearance));
                page.add_child(Self::description("The animated intro is unavailable. Continue to set up providers and learn the workspace.", appearance));
            }
            Step::Providers if self.saved_providers.is_empty() => {
                page.add_child(Self::heading("Connect a model provider", appearance));
                page.add_child(Self::description("A provider supplies the models Galaxy uses for chat. You can also take the guide now and connect one later in Settings → Providers.", appearance));
                page.add_child(Self::instructions(
                    &[
                        (
                            "Choose a provider",
                            "Select Connect a provider below, then pick the service you use.",
                        ),
                        (
                            "Connect your account",
                            "Follow the sign-in or credential instructions for that service.",
                        ),
                        (
                            "Save the connection",
                            "Follow the connection test, review the available models, then save.",
                        ),
                    ],
                    appearance,
                ));
            }
            Step::Providers => {
                page.add_child(Self::heading("Connected providers", appearance));
                page.add_child(Self::description(
                    self.saved_providers.join(", "),
                    appearance,
                ));
                page.add_child(Self::description(
                    "Choose Next to learn the workspace. You can also add another provider here.",
                    appearance,
                ));
            }
            Step::Editor(editor) => {
                page.add_child(Self::heading("Connect a model provider", appearance));
                page.add_child(ChildView::new(editor).finish());
            }
            Step::Lesson(index) => {
                let lesson = &LESSONS[*index];
                page.add_child(Self::heading(lesson.title, appearance));
                if *index == 0 {
                    let shortcut = keybinding_name_to_display_string(
                        TOGGLE_COMMAND_PALETTE_KEYBINDING_NAME,
                        app,
                    );
                    let instruction = match shortcut {
                        Some(shortcut) => format!("In the workspace, press {shortcut} to open the Command Palette."),
                        None => "In Settings → Keyboard shortcuts, assign a shortcut to Toggle command palette so you can find actions by name.".to_owned(),
                    };
                    page.add_child(Self::description(instruction, appearance));
                }
                page.add_child(Self::instructions(&lesson.instructions, appearance));
                if *index + 1 == LESSONS.len() {
                    page.add_child(Self::description(
                        "To revisit this guide, choose Open Galaxy Setup in the Command Palette.",
                        appearance,
                    ));
                }
            }
        }
        let mut controls = Flex::row().with_spacing(10.);
        if let Some((_, secondary)) = self.buttons() {
            if matches!(secondary, Some(Button::Back)) {
                controls.add_child(ChildView::new(&self.secondary).finish());
            }
            controls.add_child(ChildView::new(&self.primary).finish());
            if secondary.is_some() && !matches!(secondary, Some(Button::Back)) {
                controls.add_child(ChildView::new(&self.secondary).finish());
            }
        }
        if self.shows_music_control() {
            controls.add_child(ChildView::new(&self.music).finish());
        }
        page.add_child(controls.finish());
        page.finish()
    }
}

impl Entity for ProviderOnboardingView {
    type Event = ProviderOnboardingEvent;
}

impl TypedActionView for ProviderOnboardingView {
    type Action = ProviderOnboardingAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            ProviderOnboardingAction::Back => return self.back(ctx),
            ProviderOnboardingAction::ToggleMusic if self.shows_music_control() => {
                return ctx.emit(ProviderOnboardingEvent::ToggleMusic);
            }
            _ => (),
        }
        let Some((primary, secondary)) = self.buttons() else {
            return;
        };
        match action {
            ProviderOnboardingAction::Primary => self.activate(primary, ctx),
            ProviderOnboardingAction::Secondary => {
                if let Some(button) = secondary {
                    self.activate(button, ctx);
                }
            }
            ProviderOnboardingAction::CycleFocus { backwards } => {
                let mut buttons = vec![&self.primary];
                if matches!(secondary, Some(Button::Back)) {
                    buttons.insert(0, &self.secondary);
                } else if secondary.is_some() {
                    buttons.push(&self.secondary);
                }
                if self.shows_music_control() {
                    buttons.push(&self.music);
                }
                let index = buttons
                    .iter()
                    .position(|button| button.is_focused(ctx))
                    .unwrap_or(0);
                let step = if *backwards { buttons.len() - 1 } else { 1 };
                ctx.focus(buttons[(index + step) % buttons.len()]);
            }
            ProviderOnboardingAction::ActivateFocused => {
                if self.primary.is_focused(ctx) {
                    self.activate(primary, ctx);
                } else if self.music.is_focused(ctx) && self.shows_music_control() {
                    ctx.emit(ProviderOnboardingEvent::ToggleMusic);
                } else if self.secondary.is_focused(ctx) {
                    if let Some(button) = secondary {
                        self.activate(button, ctx);
                    }
                }
            }
            ProviderOnboardingAction::Back | ProviderOnboardingAction::ToggleMusic => {}
        }
    }
}

impl View for ProviderOnboardingView {
    fn ui_name() -> &'static str {
        "ProviderOnboardingView"
    }

    fn keymap_context(&self, _: &AppContext) -> Context {
        let mut context = Self::default_keymap_context();
        context.set.insert(if matches!(self.step, Step::Editor(_)) {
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
        let width = if matches!(self.step, Step::Editor(_)) {
            760.
        } else {
            600.
        };
        let content = ConstrainedBox::new(self.page(app, appearance))
            .with_width(width)
            .finish();
        let content = Container::new(content)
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
