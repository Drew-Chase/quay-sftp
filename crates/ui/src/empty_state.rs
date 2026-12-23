use gpui_kit::{AnyElement, App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, px};

use crate::{
    icon::{Icon, icon},
    text::{body, strong},
    theme::ThemeContext,
};

/// What a panel shows when it has nothing else to show.
#[derive(IntoElement)]
pub struct EmptyState {
    icon: Icon,
    title: SharedString,
    text: Option<SharedString>,
    action: Option<AnyElement>,
}

impl EmptyState {
    pub fn new(icon: Icon, title: impl Into<SharedString>) -> Self {
        Self {
            icon,
            title: title.into(),
            text: None,
            action: None,
        }
    }

    pub fn text(mut self, text: impl Into<SharedString>) -> Self {
        self.text = Some(text.into());
        self
    }

    pub fn action(mut self, element: impl IntoElement) -> Self {
        self.action = Some(element.into_any_element());
        self
    }
}

impl RenderOnce for EmptyState {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.colors();
        let text = self.text.map(|text| {
            div()
                .max_w(px(340.))
                .text_center()
                .child(body(text).wrap().color(colors.text_2))
        });
        div()
            .flex()
            .flex_col()
            .size_full()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .p(px(24.))
            .child(icon(self.icon).size(26.).color(colors.text_3))
            .child(strong(self.title).color(colors.text_1))
            .children(text)
            .children(self.action)
    }
}
