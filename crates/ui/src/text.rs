use std::sync::{Arc, LazyLock};

use gpui_kit::{
    AnyElement, App, Font, FontFeatures, FontWeight, Hsla, IntoElement, ParentElement, RenderOnce, SharedString,
    Styled, StyledText, TextRun, Window, div, font, prelude::FluentBuilder, px,
};

use crate::{fonts, theme::ThemeContext};

const LARGE_TEXT: f32 = 22.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TextRole {
    Title,
    Heading,
    Strong,
    Body,
    Note,
    Code,
    CodeSmall,
    Caption,
}

impl TextRole {
    fn family(self) -> &'static str {
        match self {
            Self::Code | Self::CodeSmall | Self::Caption => fonts::CODE,
            _ => fonts::INTERFACE,
        }
    }

    fn size(self) -> f32 {
        match self {
            Self::Title => 28.,
            Self::Heading => 15.,
            Self::Strong | Self::Body => 13.,
            Self::Note => 11.5,
            Self::Code => 12.,
            Self::CodeSmall => 11.,
            Self::Caption => 10.5,
        }
    }

    fn weight(self) -> FontWeight {
        match self {
            Self::Title | Self::Heading => FontWeight::SEMIBOLD,
            Self::Strong => FontWeight::MEDIUM,
            _ => FontWeight::NORMAL,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Overflow {
    Visible,
    Truncate,
    Wrap,
}

pub fn title(content: impl Into<SharedString>) -> Text {
    Text::new(content, TextRole::Title)
}

pub fn heading(content: impl Into<SharedString>) -> Text {
    Text::new(content, TextRole::Heading)
}

pub fn strong(content: impl Into<SharedString>) -> Text {
    Text::new(content, TextRole::Strong)
}

pub fn body(content: impl Into<SharedString>) -> Text {
    Text::new(content, TextRole::Body)
}

pub fn note(content: impl Into<SharedString>) -> Text {
    Text::new(content, TextRole::Note)
}

pub fn code(content: impl Into<SharedString>) -> Text {
    Text::new(content, TextRole::Code)
}

pub fn code_small(content: impl Into<SharedString>) -> Text {
    Text::new(content, TextRole::CodeSmall)
}

/// The small uppercase text above lists, fields and columns.
pub fn caption(content: impl Into<SharedString>) -> Text {
    let content: SharedString = content.into();
    Text::new(content.to_uppercase(), TextRole::Caption)
}

#[derive(Clone, IntoElement)]
pub struct Text {
    content: SharedString,
    role: TextRole,
    color: Option<Hsla>,
    size: Option<f32>,
    bold: bool,
    overflow: Overflow,
}

impl Text {
    fn new(content: impl Into<SharedString>, role: TextRole) -> Self {
        Self {
            content: content.into(),
            role,
            color: None,
            size: None,
            bold: false,
            overflow: Overflow::Visible,
        }
    }

    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }

    pub fn size(mut self, pixels: f32) -> Self {
        self.size = Some(pixels);
        self
    }

    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    pub fn truncate(mut self) -> Self {
        self.overflow = Overflow::Truncate;
        self
    }

    pub fn wrap(mut self) -> Self {
        self.overflow = Overflow::Wrap;
        self
    }

    fn weight(&self) -> FontWeight {
        match self.bold {
            true => FontWeight::BOLD,
            false => self.role.weight(),
        }
    }
}

impl RenderOnce for Text {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let quiet = matches!(self.role, TextRole::Note | TextRole::Caption);
        let color = self.color.unwrap_or_else(|| match quiet {
            true => cx.colors().text_3,
            false => window.text_style().color,
        });
        let size = self.size.unwrap_or_else(|| self.role.size());
        let weight = self.weight();
        let runs = vec![TextRun {
            len: self.content.len(),
            font: weighted(self.role.family(), weight),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        }];
        let (overflow, content) = (self.overflow, self.content);
        let layer = move || -> AnyElement {
            div()
                .map(|layer| match overflow {
                    Overflow::Visible => layer.whitespace_nowrap(),
                    Overflow::Truncate => layer.w_full().truncate(),
                    Overflow::Wrap => layer.w_full().whitespace_normal(),
                })
                .child(StyledText::new(content.clone()).with_runs(runs.clone()))
                .into_any_element()
        };
        div()
            .relative()
            .text_size(px(size))
            .line_height(px((size * 1.45).round()))
            .map(|text| match overflow {
                Overflow::Visible => text.flex_none(),
                Overflow::Truncate | Overflow::Wrap => text.min_w_0(),
            })
            .child(layer())
            .children(thickening(weight, size).map(|shift| {
                div()
                    .absolute()
                    .top_0()
                    .left(px(shift))
                    .right(px(-shift))
                    .child(layer())
            }))
    }
}

pub(crate) fn weighted(family: &'static str, weight: FontWeight) -> Font {
    Font {
        weight,
        features: without_ligatures(),
        ..font(family)
    }
}

fn without_ligatures() -> FontFeatures {
    static FEATURES: LazyLock<FontFeatures> =
        LazyLock::new(|| FontFeatures(Arc::new(vec![("calt".to_owned(), 0), ("liga".to_owned(), 0)])));
    FEATURES.clone()
}

/// Bold text is drawn twice, slightly apart, where the system can't draw a bold variable font.
fn thickening(weight: FontWeight, size: f32) -> Option<f32> {
    let shift = if size >= LARGE_TEXT { 1. } else { 0.5 };
    (weight >= FontWeight::SEMIBOLD && fonts::DRAWS_ONLY_DEFAULT_WEIGHT).then_some(shift)
}
