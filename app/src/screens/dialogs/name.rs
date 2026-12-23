use std::rc::Rc;

use gpui_kit::{
    App, AppContext, Context, DismissEvent, Entity, EventEmitter, Focusable, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, Window,
    component::input::{InputEvent, InputState},
    div, px,
};
use quay_core::RemotePath;
use quay_ui::{prelude::*, text_field::text_state};

use crate::overlay;

type Run = Rc<dyn Fn(String, &mut Window, &mut App)>;

/// Asks for the name of a file or folder.
pub struct NameDialog {
    title: SharedString,
    action: SharedString,
    input: Entity<InputState>,
    problem: Option<&'static str>,
    run: Run,
    _events: Subscription,
}

impl EventEmitter<DismissEvent> for NameDialog {}

impl NameDialog {
    pub fn open(
        title: impl Into<SharedString>,
        action: impl Into<SharedString>,
        name: &str,
        run: impl Fn(String, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) {
        let input = text_state(name.to_owned(), "", window, cx);
        let focus = input.read(cx).focus_handle(cx);
        window.defer(cx, move |window, cx| {
            focus.focus(window, cx);
            window.dispatch_action(Box::new(gpui_kit::component::input::SelectAll), cx);
        });
        let dialog = cx.new(|cx| Self {
            title: title.into(),
            action: action.into(),
            problem: None,
            run: Rc::new(run),
            _events: cx.subscribe_in(
                &input,
                window,
                |dialog: &mut Self, _, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { .. } => dialog.confirm(window, cx),
                    InputEvent::Change => {
                        dialog.problem = None;
                        cx.notify();
                    }
                    _ => {}
                },
            ),
            input,
        });
        overlay::show(dialog, cx);
    }

    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.input.read(cx).value().trim().to_owned();
        self.problem = if name.is_empty() {
            Some("Enter a name")
        } else if RemotePath::root().join(&name).is_err() {
            Some("A name can't contain a slash, or be only dots")
        } else {
            None
        };
        if self.problem.is_some() {
            cx.notify();
            return;
        }
        cx.emit(DismissEvent);
        let run = self.run.clone();
        window.defer(cx, move |window, cx| run(name, window, cx));
    }
}

impl Render for NameDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let field = TextField::new(&self.input)
            .accessible_label("Name")
            .invalid(self.problem.is_some());
        Dialog::new("name", self.title.clone())
            .width(420.)
            .on_close(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)))
            .child(div().p(px(18.)).child(Field::new("Name", field).error(self.problem)))
            .footer(spacer())
            .footer(Button::new("cancel", "Cancel").on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))))
            .footer(
                Button::new("confirm", self.action.clone())
                    .primary()
                    .on_click(cx.listener(|dialog, _, window, cx| dialog.confirm(window, cx))),
            )
    }
}
