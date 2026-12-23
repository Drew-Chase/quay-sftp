use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, AppContext, Entity, Focusable, IntoElement, ParentElement, RenderOnce, SharedString, Styled,
    Window,
    component::input::{Input, InputContentType, InputState},
    div,
    prelude::FluentBuilder,
    px,
};

use crate::{
    button::{CONTROL_HEIGHT, FlatButton},
    fonts,
    icon::{Icon, icon},
    text::{caption, code, note},
    theme::ThemeContext,
};

pub fn text_state(
    value: impl Into<SharedString>,
    placeholder: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(placeholder)
            .default_value(value)
    })
}

pub fn password_state(placeholder: impl Into<SharedString>, window: &mut Window, cx: &mut App) -> Entity<InputState> {
    cx.new(|cx| InputState::new(window, cx).masked(true).placeholder(placeholder))
}

#[derive(IntoElement)]
pub struct TextField {
    state: Entity<InputState>,
    label: Option<SharedString>,
    icon: Option<Icon>,
    prefix: Option<SharedString>,
    suffix: Option<AnyElement>,
    invalid: bool,
    disabled: bool,
    password: bool,
}

impl TextField {
    pub fn new(state: &Entity<InputState>) -> Self {
        Self {
            state: state.clone(),
            label: None,
            icon: None,
            prefix: None,
            suffix: None,
            invalid: false,
            disabled: false,
            password: false,
        }
    }

    pub fn accessible_label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn prefix(mut self, text: impl Into<SharedString>) -> Self {
        self.prefix = Some(text.into());
        self
    }

    pub fn suffix(mut self, element: impl IntoElement) -> Self {
        self.suffix = Some(element.into_any_element());
        self
    }

    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Adds a button that shows or hides what was typed.
    pub fn password(mut self) -> Self {
        self.password = true;
        self
    }

    fn input(&self, cx: &App) -> Input {
        let ink = if self.disabled {
            cx.colors().text_3
        } else {
            cx.colors().text_1
        };
        Input::new(&self.state)
            .appearance(false)
            .bordered(false)
            .focus_bordered(false)
            .disabled(self.disabled)
            .when_some(self.label.clone(), |input, label| input.aria_label(label))
            .when(self.password, |input| input.content_type(InputContentType::Password))
            .font_family(fonts::CODE)
            .text_size(px(12.5))
            .text_color(ink)
            .p_0()
            .h(px(20.))
    }
}

impl RenderOnce for TextField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.colors();
        let focused = self.state.focus_handle(cx).is_focused(window) && !self.disabled;
        let border = match (self.invalid, focused) {
            (true, _) => colors.danger,
            (false, true) => colors.accent,
            (false, false) => colors.line_strong,
        };
        let halo = focused.then(|| {
            div()
                .absolute()
                .inset(px(-4.))
                .rounded(px(11.))
                .border_3()
                .border_color(colors.accent_soft)
        });
        let input = self.input(cx);
        let reveal = self.password.then(|| reveal_button(&self.state, window, cx));
        div()
            .relative()
            .flex()
            .items_center()
            .gap(px(8.))
            .w_full()
            .min_w_0()
            .h(px(CONTROL_HEIGHT))
            .px(px(10.))
            .rounded(px(8.))
            .border_1()
            .border_color(border)
            .bg(colors.surface_1)
            .text_color(colors.text_3)
            .children(halo)
            .children(self.icon.map(icon))
            .children(self.prefix.map(code))
            .child(div().flex_1().min_w_0().child(input))
            .children(reveal)
            .children(self.suffix)
    }
}

fn reveal_button(state: &Entity<InputState>, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let masked = state.read(cx).presentation().is_masked();
    let (text, label) = if masked {
        ("Show", "Show what you typed")
    } else {
        ("Hide", "Hide what you typed")
    };
    let toggled = state.clone();
    FlatButton {
        id: ("reveal", state.entity_id()).into(),
        label: label.into(),
        selected: false,
        disabled: false,
        ink: None,
        has_tooltip: true,
    }
    .element(
        note(text).into_any_element(),
        Some(Rc::new(move |_, window, cx| {
            toggled.update(cx, |state, cx| state.toggle_masked(window, cx));
        })),
        window,
        cx,
    )
    .px(px(5.))
    .h(px(20.))
    .rounded(px(4.))
}

/// A control with its name above it and a hint or an error below.
#[derive(IntoElement)]
pub struct Field {
    title: SharedString,
    control: AnyElement,
    hint: Option<SharedString>,
    error: Option<SharedString>,
}

impl Field {
    pub fn new(title: impl Into<SharedString>, control: impl IntoElement) -> Self {
        Self {
            title: title.into(),
            control: control.into_any_element(),
            hint: None,
            error: None,
        }
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn error(mut self, error: Option<impl Into<SharedString>>) -> Self {
        self.error = error.map(Into::into);
        self
    }
}

impl RenderOnce for Field {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let message = match (self.error, self.hint) {
            (Some(error), _) => Some(note(error).wrap().color(cx.colors().danger)),
            (None, Some(hint)) => Some(note(hint).wrap()),
            (None, None) => None,
        };
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .gap(px(6.))
            .child(caption(self.title))
            .child(self.control)
            .children(message)
    }
}
