use gpui_kit::{App, IntoElement, ParentElement, Styled, div, prelude::FluentBuilder, px};

use crate::theme::ThemeContext;

pub trait QuayStyled: Styled + ParentElement + FluentBuilder + Sized {
    fn line_below(self, cx: &App) -> Self {
        self.border_b_1().border_color(cx.colors().line)
    }

    fn line_above(self, cx: &App) -> Self {
        self.border_t_1().border_color(cx.colors().line)
    }

    fn line_right(self, cx: &App) -> Self {
        self.border_r_1().border_color(cx.colors().line)
    }

    fn line_left(self, cx: &App) -> Self {
        self.border_l_1().border_color(cx.colors().line)
    }

    /// A box that sits in the page, such as a card.
    fn card(self, cx: &App) -> Self {
        self.bg(cx.colors().surface_1)
            .border_1()
            .border_color(cx.colors().line)
            .rounded(px(14.))
    }

    /// A box that floats above the page, such as a menu or a dialog.
    fn floating(self, cx: &App) -> Self {
        self.bg(cx.colors().surface_1)
            .border_1()
            .border_color(cx.colors().line_strong)
            .rounded(px(10.))
            .shadow_lg()
    }

    /// The bright strip at the start of a selected row.
    fn selection_bar(self, visible: bool, cx: &App) -> Self {
        self.when(visible, |element| {
            element.relative().child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(2.))
                    .bg(cx.colors().accent),
            )
        })
    }
}

impl<E: Styled + ParentElement + FluentBuilder> QuayStyled for E {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FocusRing {
    Outside,
    Inside,
}

impl FocusRing {
    pub(crate) fn when(self, visible: bool, cx: &App) -> Option<impl IntoElement + use<>> {
        let (offset, radius) = match self {
            Self::Outside => (px(-3.), px(10.)),
            Self::Inside => (px(0.), px(6.)),
        };
        let color = cx.colors().accent;
        visible.then(|| {
            div()
                .absolute()
                .inset(offset)
                .border_2()
                .border_color(color)
                .rounded(radius)
        })
    }
}
