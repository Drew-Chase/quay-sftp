use gpui_kit::{App, Div, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, px};

use crate::{
    icon::{Icon, icon},
    text::body,
    theme::ThemeContext,
};

pub fn line() -> Div {
    div().flex().items_center().gap(px(8.)).min_w_0()
}

pub fn column() -> Div {
    div().flex().flex_col().gap(px(8.)).min_w_0()
}

pub fn spacer() -> Div {
    div().flex_1()
}

pub fn divider(cx: &App) -> Div {
    div().flex_none().h(px(1.)).w_full().bg(cx.colors().line)
}

/// A short upright line between groups of buttons.
pub fn separator(cx: &App) -> Div {
    div().flex_none().w(px(1.)).h(px(20.)).bg(cx.colors().line)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tone {
    Info,
    Warning,
    Error,
}

/// A colored box with something the reader has to know.
#[derive(IntoElement)]
pub struct Notice {
    text: SharedString,
    tone: Tone,
}

impl Notice {
    pub fn info(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            tone: Tone::Info,
        }
    }

    pub fn warning(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            tone: Tone::Warning,
        }
    }

    pub fn error(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            tone: Tone::Error,
        }
    }
}

impl RenderOnce for Notice {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.colors();
        let (color, glyph) = match self.tone {
            Tone::Info => (colors.accent, Icon::Info),
            Tone::Warning => (colors.warn, Icon::Alert),
            Tone::Error => (colors.danger, Icon::Error),
        };
        div()
            .flex()
            .flex_none()
            .gap(px(10.))
            .px(px(12.))
            .py(px(10.))
            .rounded(px(8.))
            .border_1()
            .border_color(color.opacity(0.35))
            .bg(color.opacity(0.08))
            .child(div().pt(px(2.)).child(icon(glyph).color(color)))
            .child(div().flex_1().min_w_0().child(body(self.text).size(12.5).wrap()))
    }
}
