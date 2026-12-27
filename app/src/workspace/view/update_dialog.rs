use byte_unit::{Byte, UnitType};
use galaxyui::elements::{
    Align, ConstrainedBox, Container, CornerRadius, Element, Flex, FormattedTextElement,
    HighlightedHyperlink, ParentElement, Percentage, Radius, Rect,
};
use galaxyui::fonts::Weight;
use galaxyui::{AppContext, Entity, SingletonEntity, TypedActionView, View, ViewContext};
use markdown_parser::{FormattedText, FormattedTextFragment, FormattedTextLine};
use ui_components::{button, Component as _, Options as _};

use crate::appearance::Appearance;
use crate::autoupdate::{github, AutoupdateStage, AutoupdateState, AutoupdateStateEvent};
use crate::modal::ModalAction;
use crate::workspace::WorkspaceAction;

pub(super) struct UpdateDialog {
    primary: button::Button,
    release: button::Button,
    skip: button::Button,
    later: button::Button,
    notes_link: HighlightedHyperlink,
}

impl Default for UpdateDialog {
    fn default() -> Self {
        Self {
            primary: Default::default(),
            release: Default::default(),
            skip: Default::default(),
            later: Default::default(),
            notes_link: Default::default(),
        }
    }
}

#[derive(Copy, Clone, Debug)]
pub(super) enum UpdateDialogAction {
    Apply,
    RetryDownload,
    OpenRelease,
    Skip,
    Later,
}

impl UpdateDialog {
    pub(super) fn new(ctx: &mut ViewContext<Self>) -> Self {
        let updater = AutoupdateState::handle(ctx);
        ctx.observe(&updater, |_, _, ctx| ctx.notify());
        ctx.subscribe_to_model(&updater, |_, _, event, ctx| {
            if matches!(event, AutoupdateStateEvent::DownloadProgress) {
                ctx.notify();
            }
        });
        Self::default()
    }
}

impl Entity for UpdateDialog {
    type Event = ();
}

impl TypedActionView for UpdateDialog {
    type Action = UpdateDialogAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            UpdateDialogAction::Apply => {
                ctx.dispatch_typed_action_deferred(WorkspaceAction::ApplyUpdate)
            }
            UpdateDialogAction::RetryDownload => AutoupdateState::handle(ctx)
                .update(ctx, |state, ctx| state.retry_dialog_download(ctx)),
            UpdateDialogAction::OpenRelease => {
                let state = AutoupdateState::as_ref(ctx);
                let url = if matches!(
                    state.stage(),
                    AutoupdateStage::UnableToUpdateToNewVersion { .. }
                        | AutoupdateStage::UnableToLaunchNewVersion { .. }
                ) {
                    github::manual_download_url(state.dialog_version())
                } else {
                    github::release_page(state.dialog_version())
                };
                ctx.open_url(&url);
            }
            UpdateDialogAction::Skip => {
                ctx.dispatch_typed_action_deferred(WorkspaceAction::SkipUpdateVersion)
            }
            UpdateDialogAction::Later => ctx.dispatch_typed_action_deferred(ModalAction::Close),
        }
    }
}

impl View for UpdateDialog {
    fn ui_name() -> &'static str {
        "UpdateDialog"
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let state = AutoupdateState::as_ref(app);
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();
        let mut body = Flex::column().with_spacing(12.);
        if let Some(version) = state.dialog_version() {
            let label = match &version.galaxy_update {
                Some(update) if update.channel == "beta" => {
                    format!("Galaxy Beta · {:.8}", update.source_commit)
                }
                _ => format!("Galaxy {}", version.version),
            };
            body.add_child(
                FormattedTextElement::from_str(label, appearance.header_font_family(), 18.)
                    .with_weight(Weight::Semibold)
                    .with_color(theme.active_ui_text_color().into_solid())
                    .finish(),
            );
        }

        let progress = state.download_progress().filter(|(_, total)| *total > 0);
        let status = match (state.stage(), progress) {
            (AutoupdateStage::DownloadingUpdate, Some((received, total))) if received < total => {
                let received_size =
                    Byte::from_u64(received).get_appropriate_unit(UnitType::Decimal);
                let total_size = Byte::from_u64(total).get_appropriate_unit(UnitType::Decimal);
                let percent = received.saturating_mul(100) / total;
                format!("Downloading {percent}% · {received_size:.1} of {total_size:.1}")
            }
            (AutoupdateStage::DownloadingUpdate, Some(_)) => {
                "Download complete. Verifying and preparing the update…".to_owned()
            }
            (AutoupdateStage::UpdateReady { .. }, _) => "Ready to install.".to_owned(),
            (AutoupdateStage::UpdatedPendingRestart { .. }, _) => {
                "Update installed. Restart Galaxy to use it.".to_owned()
            }
            _ => state.status_message(),
        };
        body.add_child(
            FormattedTextElement::from_str(status, appearance.ui_font_family(), 14.)
                .with_color(theme.active_ui_text_color().into_solid())
                .finish(),
        );
        if matches!(state.stage(), AutoupdateStage::DownloadingUpdate) {
            if let Some((received, total)) = progress {
                let radius = CornerRadius::with_all(Radius::Pixels(3.));
                let fill = Rect::new()
                    .with_corner_radius(radius)
                    .with_background(theme.accent());
                let fraction = received.min(total) as f32 / total as f32;
                let track = Container::new(
                    Align::new(Percentage::width(fraction, fill.finish()).finish())
                        .left()
                        .finish(),
                )
                .with_corner_radius(radius)
                .with_background(theme.outline());
                body.add_child(ConstrainedBox::new(track.finish()).with_height(6.).finish());
            }
        }

        if let Some(notes) = state.release_notes() {
            let formatted = markdown_parser::parse_markdown(notes).unwrap_or_else(|_| {
                FormattedText::new([FormattedTextLine::Line(vec![
                    FormattedTextFragment::plain_text(notes),
                ])])
            });
            body.add_child(
                FormattedTextElement::new(
                    formatted,
                    appearance.ui_font_size(),
                    appearance.ui_font_family(),
                    appearance.ui_font_family(),
                    theme.active_ui_text_color().into(),
                    self.notes_link.clone(),
                )
                .finish(),
            );
        } else if state.release_notes_unavailable() {
            body.add_child(
                FormattedTextElement::from_str(
                    "Release notes are unavailable. Open the release on GitHub to read them.",
                    appearance.ui_font_family(),
                    13.,
                )
                .with_color(theme.nonactive_ui_text_color().into_solid())
                .finish(),
            );
        }

        let primary = match state.stage() {
            AutoupdateStage::DownloadingUpdate => Some(("Install and restart", None)),
            AutoupdateStage::UpdateReady { .. } => {
                Some(("Install and restart", Some(UpdateDialogAction::Apply)))
            }
            AutoupdateStage::UpdatedPendingRestart { .. } => {
                Some(("Restart Galaxy", Some(UpdateDialogAction::Apply)))
            }
            _ if state.can_retry_dialog_download() => {
                Some(("Retry download", Some(UpdateDialogAction::RetryDownload)))
            }
            _ => None,
        };
        let needs_manual_download = matches!(
            state.stage(),
            AutoupdateStage::UnableToUpdateToNewVersion { .. }
                | AutoupdateStage::UnableToLaunchNewVersion { .. }
        );
        let mut actions = Flex::row().with_spacing(8.);
        if let Some((label, action)) = primary {
            actions.add_child(render_button(
                &self.primary,
                appearance,
                label,
                &button::themes::Primary,
                action,
            ));
        }
        let release_label = if needs_manual_download {
            "Download from GitHub"
        } else {
            "Open on GitHub"
        };
        actions.add_child(render_button(
            &self.release,
            appearance,
            release_label,
            &button::themes::Secondary,
            Some(UpdateDialogAction::OpenRelease),
        ));
        if state.dialog_version().is_some() {
            actions.add_child(render_button(
                &self.skip,
                appearance,
                "Skip this version",
                &button::themes::Secondary,
                Some(UpdateDialogAction::Skip),
            ));
        }
        actions.add_child(render_button(
            &self.later,
            appearance,
            "Later",
            &button::themes::Naked,
            Some(UpdateDialogAction::Later),
        ));
        body.with_child(actions.finish()).finish()
    }
}

fn render_button(
    button: &button::Button,
    appearance: &Appearance,
    label: &'static str,
    theme: &dyn button::Theme,
    action: Option<UpdateDialogAction>,
) -> Box<dyn Element> {
    let mut options = button::Options::default(appearance);
    if let Some(action) = action {
        options.on_click = Some(Box::new(move |ctx, _, _| ctx.dispatch_typed_action(action)));
    } else {
        options.disabled = true;
    }
    button.render(
        appearance,
        button::Params {
            content: button::Content::Label(label.into()),
            theme,
            options,
        },
    )
}
