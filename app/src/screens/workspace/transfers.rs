use gpui_kit::{
    AnyElement, App, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, Window,
    base::dock::{Panel, PanelEvent},
    div,
    prelude::FluentBuilder,
    px, uniform_list,
};
use quay_transfer::{Direction, State, Transfer};
use quay_ui::{dock::PanelFace, empty_state::EmptyState, prelude::*, progress::ProgressBar};

use crate::format;
use crate::screens::dialogs::ConflictDialog;
use crate::screens::sentence;
use crate::session::Session;

const ROW_HEIGHT: f32 = 48.;

/// The queue of uploads and downloads.
pub struct TransfersPanel {
    session: Entity<Session>,
    focus: FocusHandle,
    _changes: Subscription,
}

impl EventEmitter<PanelEvent> for TransfersPanel {}

impl TransfersPanel {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            _changes: cx.observe(&session, |_, _, cx| cx.notify()),
            session,
        }
    }

    fn row(&self, transfer: &Transfer, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = cx.colors();
        let id = transfer.id;
        let (mark, from, to) = match transfer.direction {
            Direction::Upload => (
                Icon::Upload,
                transfer.local.display().to_string(),
                transfer.remote.as_str().to_owned(),
            ),
            Direction::Download => (
                Icon::Download,
                transfer.remote.as_str().to_owned(),
                transfer.local.display().to_string(),
            ),
        };
        let ink = match transfer.state {
            State::Failed(_) => colors.danger,
            State::Asking => colors.warn,
            State::Done => colors.ok,
            _ => colors.accent,
        };
        let button =
            |name: &'static str, mark: Icon, run: fn(&Session, quay_transfer::TransferId), cx: &mut Context<Self>| {
                IconButton::new((name, id.number()), mark, name)
                    .small()
                    .on_click(cx.listener(move |panel, _, _, cx| run(panel.session.read(cx), id)))
            };
        let mut buttons: Vec<AnyElement> = Vec::new();
        match &transfer.state {
            State::Running | State::Waiting => {
                buttons
                    .push(button("Pause", Icon::Pause, |session, id| session.queue().pause(id), cx).into_any_element());
            }
            State::Paused => {
                buttons.push(
                    button("Resume", Icon::Play, |session, id| session.queue().resume(id), cx).into_any_element(),
                );
            }
            State::Failed(_) => {
                buttons.push(
                    button("Try again", Icon::Refresh, |session, id| session.queue().resume(id), cx).into_any_element(),
                );
            }
            State::Asking => {
                let session = self.session.clone();
                let decide = Button::new(("decide", id.number()), "Decide")
                    .on_click(move |_, _, cx| ConflictDialog::open(session.clone(), cx));
                buttons.push(decide.into_any_element());
            }
            State::Done | State::Skipped => {}
        }
        if !transfer.state.is_over() {
            buttons
                .push(button("Cancel", Icon::Close, |session, id| session.queue().cancel(id), cx).into_any_element());
        }
        line()
            .h(px(ROW_HEIGHT))
            .w_full()
            .px(px(14.))
            .gap(px(12.))
            .line_below(cx)
            .child(icon(mark).color(ink))
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .child(body(transfer.name()).size(12.5).truncate())
                    .child(code_small(format!("{from} → {to}")).truncate().color(colors.text_3)),
            )
            .child(
                column()
                    .flex_none()
                    .w(px(240.))
                    .gap(px(5.))
                    .child(code_small(status(transfer)).truncate().color(match transfer.state {
                        State::Failed(_) => colors.danger,
                        _ => colors.text_2,
                    }))
                    .child(ProgressBar::new(transfer.progress()).color(ink)),
            )
            .child(line().flex_none().w(px(64.)).justify_end().children(buttons))
    }
}

fn status(transfer: &Transfer) -> String {
    let done = format::size(transfer.done);
    match &transfer.state {
        State::Waiting => "Waiting".to_owned(),
        State::Running if transfer.is_folder => "Reading the folder".to_owned(),
        State::Running => {
            let total = transfer.size.map(|size| format!(" of {}", format::size(size)));
            format!(
                "{done}{} · {}/s",
                total.unwrap_or_default(),
                format::size(transfer.bytes_per_second)
            )
        }
        State::Paused => format!("Paused at {done}"),
        State::Asking => "The target exists".to_owned(),
        State::Done if transfer.is_folder => "Done".to_owned(),
        State::Done => format!("Done · {done}"),
        State::Skipped => "Skipped".to_owned(),
        State::Failed(reason) => sentence(reason),
    }
}

impl Focusable for TransfersPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for TransfersPanel {
    fn panel_name(&self) -> &'static str {
        "Transfers"
    }
}

impl PanelFace for TransfersPanel {
    fn title(&self, _: &App) -> SharedString {
        "Transfers".into()
    }

    fn mark(&self, _: &App) -> Option<Icon> {
        Some(Icon::Transfers)
    }
}

impl Render for TransfersPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let transfers = self.session.read(cx).transfers().clone();
        let active = self.session.read(cx).active_transfers();
        let has_finished = transfers.iter().any(|transfer| transfer.state.is_over());
        let panel = div().flex().flex_col().size_full().track_focus(&self.focus);
        if transfers.is_empty() {
            return panel.child(
                EmptyState::new(Icon::Transfers, "No transfers").text("Files you upload or download show up here."),
            );
        }
        let clear = Button::new("clear-finished", "Clear finished")
            .ghost()
            .on_click(cx.listener(|panel, _, _, cx| panel.session.read(cx).queue().clear_finished()));
        let bar = line()
            .flex_none()
            .h(px(36.))
            .px(px(14.))
            .justify_between()
            .line_below(cx)
            .child(code_small(format!("{active} active · {} in total", transfers.len())).color(cx.colors().text_3))
            .when(has_finished, |bar| bar.child(clear));
        let count = transfers.len();
        let rows = cx.processor(move |panel: &mut Self, range: std::ops::Range<usize>, _, cx| {
            // The queue may have been cleared since the count was taken.
            range
                .filter_map(|index| transfers.get(index))
                .map(|transfer| panel.row(transfer, cx))
                .collect::<Vec<_>>()
        });
        panel.child(bar).child(
            div()
                .flex_1()
                .min_h_0()
                .child(uniform_list("transfers", count, rows).size_full()),
        )
    }
}
