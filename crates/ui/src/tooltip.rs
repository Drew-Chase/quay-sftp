use gpui_kit::{
    AnyView, App, AppContext, Context, IntoElement, ParentElement, Render, SharedString, Styled, Window, div, px,
};

use crate::{style::QuayStyled, text::note, theme::ThemeContext};

struct Tooltip {
    text: SharedString,
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let text = note(self.text.clone()).wrap().color(cx.colors().text_1);
        div().p(px(8.)).child(
            div()
                .max_w(px(360.))
                .px(px(9.))
                .py(px(5.))
                .floating(cx)
                .rounded(px(6.))
                .child(text),
        )
    }
}

pub fn tooltip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_, cx| cx.new(|_| Tooltip { text: text.clone() }).into()
}
