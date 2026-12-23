use std::rc::Rc;

use gpui_kit::{
    App, ClickEvent, Div, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window,
    WindowControlArea, div, px, rgb,
};

use crate::{
    button::FlatButton,
    control::Handler,
    fonts,
    icon::{Icon, icon},
    layout::line,
    style::QuayStyled,
    text::code_small,
    theme::ThemeContext,
};

pub const TITLE_BAR_HEIGHT: f32 = 44.;
const STATUS_BAR_HEIGHT: f32 = 24.;

pub fn root(cx: &App) -> Div {
    div()
        .relative()
        .flex()
        .flex_col()
        .size_full()
        .bg(cx.colors().background)
        .text_color(cx.colors().text_1)
        .font_family(fonts::INTERFACE)
        .text_size(px(13.))
        .line_height(px(19.))
}

pub fn title_bar(cx: &App) -> Div {
    line()
        .flex_none()
        .h(px(TITLE_BAR_HEIGHT))
        .bg(cx.colors().surface_0)
        .line_below(cx)
}

/// A title bar that lets the screen behind it show through.
pub fn floating_title_bar(name: impl Into<SharedString>, cx: &App) -> Div {
    let name = div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(code_small(name).color(cx.colors().text_1.opacity(0.85)));
    line().relative().flex_none().h(px(TITLE_BAR_HEIGHT)).child(name)
}

pub fn status_bar(cx: &App) -> Div {
    line()
        .flex_none()
        .gap(px(14.))
        .h(px(STATUS_BAR_HEIGHT))
        .px(px(12.))
        .overflow_hidden()
        .bg(cx.colors().surface_0)
        .text_color(cx.colors().text_3)
        .line_above(cx)
}

/// The buttons that minimize, maximize and close the window, where the system doesn't draw them.
#[derive(IntoElement)]
pub struct WindowButtons {
    can_minimize: bool,
    can_maximize: bool,
    on_close: Handler<ClickEvent>,
}

impl WindowButtons {
    pub fn new(on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        Self {
            can_minimize: true,
            can_maximize: true,
            on_close: Rc::new(on_close),
        }
    }

    pub fn can_minimize(mut self, can_minimize: bool) -> Self {
        self.can_minimize = can_minimize;
        self
    }

    pub fn can_maximize(mut self, can_maximize: bool) -> Self {
        self.can_maximize = can_maximize;
        self
    }
}

impl RenderOnce for WindowButtons {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let minimize = self.can_minimize.then(|| {
            let minimize: Handler<ClickEvent> = Rc::new(|_, window, _| window.minimize_window());
            window_button("minimize", "Minimize", Icon::Minimize, minimize, window, cx)
                .window_control_area(WindowControlArea::Min)
        });
        let maximize = self.can_maximize.then(|| {
            let (label, glyph) = match window.is_maximized() {
                true => ("Restore", Icon::Restore),
                false => ("Maximize", Icon::Maximize),
            };
            let zoom: Handler<ClickEvent> = Rc::new(|_, window, _| window.zoom_window());
            window_button("maximize", label, glyph, zoom, window, cx).window_control_area(WindowControlArea::Max)
        });
        let close = window_button("close-window", "Close", Icon::CloseWindow, self.on_close, window, cx)
            .hover(|button| button.bg(rgb(0xe81123)).text_color(gpui_kit::white()))
            .window_control_area(WindowControlArea::Close);
        div()
            .flex()
            .flex_none()
            .children(minimize)
            .children(maximize)
            .child(close)
    }
}

fn window_button(
    id: &'static str,
    label: &'static str,
    glyph: Icon,
    on_click: Handler<ClickEvent>,
    window: &mut Window,
    cx: &mut App,
) -> impl InteractiveElement + IntoElement + use<> {
    FlatButton {
        id: id.into(),
        label: label.into(),
        selected: false,
        disabled: false,
        ink: None,
        has_tooltip: false,
    }
    .element(icon(glyph).size(13.).into_any_element(), Some(on_click), window, cx)
    .w(px(46.))
    .h(px(TITLE_BAR_HEIGHT - 1.))
}
