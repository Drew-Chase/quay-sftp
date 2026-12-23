use std::rc::Rc;

use gpui_kit::{
    App, AppContext, Context, DismissEvent, Entity, EventEmitter, IntoElement, ParentElement, Render, SharedString,
    Styled, Subscription, Window,
    component::input::{InputEvent, InputState},
    div, px,
};
use quay_core::Permissions;
use quay_ui::{prelude::*, text_field::text_state, toggle::Checkbox};

use crate::overlay;

type Run = Rc<dyn Fn(Permissions, &mut Window, &mut App)>;

const PEOPLE: [(&str, u32); 3] = [("Owner", 6), ("Group", 3), ("Everyone", 0)];
const RIGHTS: [(&str, u32); 3] = [("Read", 4), ("Write", 2), ("Run", 1)];

/// Changes Unix permissions with checkboxes or as a number.
pub struct PermissionsDialog {
    title: SharedString,
    permissions: Permissions,
    number: Entity<InputState>,
    is_valid: bool,
    run: Run,
    _events: Subscription,
}

impl EventEmitter<DismissEvent> for PermissionsDialog {}

impl PermissionsDialog {
    pub fn open(
        title: impl Into<SharedString>,
        permissions: Permissions,
        run: impl Fn(Permissions, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) {
        let number = text_state(permissions.octal(), "755", window, cx);
        let dialog = cx.new(|cx| Self {
            title: title.into(),
            permissions,
            is_valid: true,
            run: Rc::new(run),
            _events: cx.subscribe_in(
                &number,
                window,
                |dialog: &mut Self, _, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => dialog.read_number(cx),
                    InputEvent::PressEnter { .. } => dialog.confirm(window, cx),
                    _ => {}
                },
            ),
            number,
        });
        overlay::show(dialog, cx);
    }

    fn read_number(&mut self, cx: &mut Context<Self>) {
        let typed = Permissions::from_octal(self.number.read(cx).value().trim());
        self.is_valid = typed.is_some();
        self.permissions = typed.unwrap_or(self.permissions);
        cx.notify();
    }

    fn set(&mut self, bits: u32, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.permissions = self.permissions.with(bits, on);
        self.is_valid = true;
        let text = self.permissions.octal();
        self.number.update(cx, |number, cx| number.set_value(text, window, cx));
        cx.notify();
    }

    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_valid {
            return;
        }
        cx.emit(DismissEvent);
        let (run, permissions) = (self.run.clone(), self.permissions);
        window.defer(cx, move |window, cx| run(permissions, window, cx));
    }
}

impl Render for PermissionsDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = PEOPLE.map(|(person, shift)| {
            let boxes = RIGHTS.map(|(right, bit)| {
                let bits = bit << shift;
                let change = cx.listener(move |dialog: &mut Self, on: &bool, window, cx| {
                    dialog.set(bits, *on, window, cx);
                });
                div().w(px(86.)).child(
                    Checkbox::new(
                        SharedString::from(format!("{person} {right}")),
                        self.permissions.contains(bits),
                    )
                    .label(right)
                    .on_change(change),
                )
            });
            line().child(div().w(px(110.)).child(strong(person))).children(boxes)
        });
        let number = Field::new(
            "As a number",
            TextField::new(&self.number)
                .accessible_label("As a number")
                .invalid(!self.is_valid),
        )
        .hint(self.permissions.to_string())
        .error((!self.is_valid).then_some("Use three or four digits from 0 to 7"));
        Dialog::new("permissions", self.title.clone())
            .width(440.)
            .on_close(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)))
            .child(
                column()
                    .gap(px(12.))
                    .p(px(18.))
                    .children(rows)
                    .child(div().w(px(150.)).child(number)),
            )
            .footer(spacer())
            .footer(Button::new("cancel", "Cancel").on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))))
            .footer(
                Button::new("confirm", "Apply")
                    .primary()
                    .disabled(!self.is_valid)
                    .on_click(cx.listener(|dialog, _, window, cx| dialog.confirm(window, cx))),
            )
    }
}
