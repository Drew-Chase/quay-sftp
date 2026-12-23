use gpui_kit::{App, Hsla, IntoElement, ParentElement, RenderOnce, Styled, Window, div, px, relative};

use crate::theme::ThemeContext;

#[derive(IntoElement)]
pub struct ProgressBar {
    share: f32,
    color: Option<Hsla>,
}

impl ProgressBar {
    /// `share` runs from 0 to 1.
    pub fn new(share: f32) -> Self {
        Self {
            share: share.clamp(0., 1.),
            color: None,
        }
    }

    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
}

impl RenderOnce for ProgressBar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.colors();
        let filled = div()
            .h_full()
            .w(relative(self.share))
            .rounded_full()
            .bg(self.color.unwrap_or(colors.accent));
        div()
            .w_full()
            .h(px(3.))
            .rounded_full()
            .bg(colors.surface_3)
            .child(filled)
    }
}
