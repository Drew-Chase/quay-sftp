use gpui_kit::{
    App, AppContext, Context, DismissEvent, Entity, EventEmitter, IntoElement, ParentElement, Render, Styled,
    Subscription, Window, px,
};
use quay_transfer::{Choice, Direction, State, Transfer};
use quay_ui::{prelude::*, toggle::Checkbox};

use crate::format;
use crate::overlay;
use crate::session::Session;

/// Asks what to do about targets that exist, one transfer after the other.
pub struct ConflictDialog {
    session: Entity<Session>,
    for_all: bool,
    _changes: Subscription,
}

impl EventEmitter<DismissEvent> for ConflictDialog {}

impl ConflictDialog {
    pub fn open(session: Entity<Session>, cx: &mut App) {
        let dialog = cx.new(|cx| Self {
            _changes: cx.observe(&session, |dialog: &mut Self, _, cx| {
                if dialog.asking(cx).is_empty() {
                    cx.emit(DismissEvent);
                }
                cx.notify();
            }),
            session,
            for_all: false,
        });
        overlay::show(dialog, cx);
    }

    fn asking(&self, cx: &App) -> Vec<Transfer> {
        let transfers = self.session.read(cx).transfers().iter();
        transfers
            .filter(|transfer| transfer.state == State::Asking)
            .cloned()
            .collect()
    }

    fn answer(&mut self, choice: Choice, cx: &mut Context<Self>) {
        if let Some(transfer) = self.asking(cx).first() {
            self.session.read(cx).queue().answer(transfer.id, choice, self.for_all);
        }
    }
}

impl Render for ConflictDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let asking = self.asking(cx);
        let mut content = column().gap(px(12.)).p(px(18.));
        if let Some(transfer) = asking.first() {
            let (place, target) = match transfer.direction {
                Direction::Download => ("on this computer", transfer.local.display().to_string()),
                Direction::Upload => ("on the server", transfer.remote.as_str().to_owned()),
            };
            let size = transfer
                .size
                .map(|size| format!(" The new file has {}.", format::size(size)));
            let text = format!("A file with this name exists {place}.{}", size.unwrap_or_default());
            content = content.child(code(target).wrap()).child(body(text).wrap());
        }
        if asking.len() > 1 {
            let label = format!(
                "Do the same for the {} that wait",
                format::count(asking.len() - 1, "other")
            );
            content = content.child(
                Checkbox::new("for-all", self.for_all)
                    .label(label)
                    .on_change(cx.listener(|dialog, on: &bool, _, cx| {
                        dialog.for_all = *on;
                        cx.notify();
                    })),
            );
        }
        let button = |id: &'static str, label: &'static str, choice: Choice, cx: &mut Context<Self>| {
            Button::new(id, label).on_click(cx.listener(move |dialog, _, _, cx| dialog.answer(choice, cx)))
        };
        let name = asking.first().map(Transfer::name).unwrap_or_default();
        Dialog::new("conflict", format!("Replace {name}?"))
            .width(500.)
            .on_close(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)))
            .child(content)
            .footer(spacer())
            .footer(button("skip", "Skip", Choice::Skip, cx))
            .footer(button("keep-both", "Keep both", Choice::KeepBoth, cx))
            .footer(button("replace", "Replace", Choice::Replace, cx).danger())
    }
}
