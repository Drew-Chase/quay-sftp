mod conflict;
mod import;
mod name;
mod permissions;

use std::rc::Rc;

use gpui_kit::{
    App, AppContext, Context, DismissEvent, EventEmitter, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Render, SharedString, Styled, Window, div, px,
};
use quay_ui::prelude::*;

use crate::overlay;

pub use conflict::ConflictDialog;
pub use import::import_ssh_config;
pub use name::NameDialog;
pub use permissions::PermissionsDialog;

type Run = Rc<dyn Fn(&mut Window, &mut App)>;

struct Choice {
    label: SharedString,
    is_danger: bool,
    run: Run,
}

/// Asks before something that can't be undone. Closing it does nothing.
pub struct ConfirmDialog {
    title: SharedString,
    text: SharedString,
    main: Choice,
    /// Another way to go on.
    other: Option<Choice>,
}

impl EventEmitter<DismissEvent> for ConfirmDialog {}

impl ConfirmDialog {
    pub fn new(title: impl Into<SharedString>, text: impl Into<SharedString>, action: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            text: text.into(),
            main: Choice {
                label: action.into(),
                is_danger: false,
                run: Rc::new(|_, _| ()),
            },
            other: None,
        }
    }

    pub fn danger(mut self) -> Self {
        self.main.is_danger = true;
        self
    }

    pub fn on_confirm(mut self, run: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.main.run = Rc::new(run);
        self
    }

    pub fn other(
        mut self,
        label: impl Into<SharedString>,
        is_danger: bool,
        run: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.other = Some(Choice {
            label: label.into(),
            is_danger,
            run: Rc::new(run),
        });
        self
    }

    pub fn open(self, _: &mut Window, cx: &mut App) {
        let dialog = cx.new(|_| self);
        overlay::show(dialog, cx);
    }
}

/// Closes the dialog first, so that the action finds the focus where it was.
fn choose(run: Run, window: &mut Window, cx: &mut Context<ConfirmDialog>) {
    cx.emit(DismissEvent);
    window.defer(cx, move |window, cx| run(window, cx));
}

fn choice_button(id: &'static str, choice: &Choice, cx: &mut Context<ConfirmDialog>) -> Button {
    let run = choice.run.clone();
    let button = Button::new(id, choice.label.clone())
        .on_click(cx.listener(move |_, _, window, cx| choose(run.clone(), window, cx)));
    if choice.is_danger { button.danger() } else { button }
}

impl Render for ConfirmDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let main = choice_button("confirm", &self.main, cx);
        let main = if self.main.is_danger { main } else { main.primary() };
        let other = self.other.as_ref().map(|other| choice_button("other", other, cx));
        let cancel = Button::new("cancel", "Cancel").on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)));
        let run = self.main.run.clone();
        let on_key = cx.listener(move |_, event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "enter" {
                cx.stop_propagation();
                choose(run.clone(), window, cx);
            }
        });
        let text = div().p(px(18.)).child(body(self.text.clone()).wrap());
        let dialog = Dialog::new("question", self.title.clone())
            .width(440.)
            .on_close(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)))
            .child(text)
            .footer(spacer())
            .footer(cancel);
        let dialog = match other {
            Some(other) => dialog.footer(other),
            None => dialog,
        };
        div().on_key_down(on_key).child(dialog.footer(main))
    }
}
