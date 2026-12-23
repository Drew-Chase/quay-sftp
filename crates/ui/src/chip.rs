use gpui_kit::{App, Hsla, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, px};

use crate::{text::code_small, theme::ThemeContext};

/// A small label, such as a tag or a protocol name.
#[derive(IntoElement)]
pub struct Chip {
    text: SharedString,
    color: Option<Hsla>,
}

impl Chip {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            color: None,
        }
    }

    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
}

impl RenderOnce for Chip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let ink = self.color.unwrap_or(cx.colors().text_2);
        div()
            .flex_none()
            .px(px(7.))
            .py(px(1.))
            .rounded(px(4.))
            .bg(ink.opacity(0.12))
            .child(code_small(self.text).size(10.5).color(ink))
    }
}

#[derive(IntoElement)]
pub struct StatusDot(Hsla);

impl StatusDot {
    pub fn new(color: Hsla) -> Self {
        Self(color)
    }
}

impl RenderOnce for StatusDot {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div().flex_none().size(px(7.)).rounded_full().bg(self.0)
    }
}
