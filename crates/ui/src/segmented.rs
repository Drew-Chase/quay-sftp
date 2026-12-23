use std::rc::Rc;

use gpui_kit::{
    App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, Toggled, Window, div, prelude::FluentBuilder, px,
};

use crate::{
    button::CONTROL_HEIGHT,
    control::{ChoiceGroup, Handler, Interactive},
    icon::{Icon, icon},
    style::FocusRing,
    text::strong,
    theme::ThemeContext,
    tooltip::tooltip,
};

/// A row of choices of which one is on.
#[derive(IntoElement)]
pub struct SegmentedControl {
    id: ElementId,
    label: SharedString,
    choices: Vec<(SharedString, Option<Icon>)>,
    selected: Option<usize>,
    on_select: Option<Handler<usize>>,
}

impl SegmentedControl {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, selected: Option<usize>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            choices: Vec::new(),
            selected,
            on_select: None,
        }
    }

    pub fn choice(mut self, choice: impl Into<SharedString>) -> Self {
        self.choices.push((choice.into(), None));
        self
    }

    /// Shows only the icon and moves the label into the tooltip.
    pub fn icon(mut self, icon: Icon, label: impl Into<SharedString>) -> Self {
        self.choices.push((label.into(), Some(icon)));
        self
    }

    pub fn on_select(mut self, handler: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for SegmentedControl {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let group = ChoiceGroup::new(&self.id, self.choices.len(), self.selected, self.on_select, window, cx);
        let choices = self
            .choices
            .into_iter()
            .enumerate()
            .map(|(index, choice)| choice_element(&group, index, choice, window, cx))
            .collect::<Vec<_>>();
        div()
            .id(self.id)
            .role(Role::RadioGroup)
            .aria_label(self.label)
            .flex()
            .flex_none()
            .h(px(CONTROL_HEIGHT))
            .p(px(2.))
            .gap(px(2.))
            .rounded(px(8.))
            .border_1()
            .border_color(cx.colors().line)
            .bg(cx.colors().surface_1)
            .children(choices)
    }
}

fn choice_element(
    group: &ChoiceGroup,
    index: usize,
    (label, glyph): (SharedString, Option<Icon>),
    window: &Window,
    cx: &App,
) -> impl IntoElement + use<> {
    let colors = cx.colors();
    let state = group.state(index);
    let is_selected = group.is_selected(index);
    let ink = match (is_selected, state.is_hovered(cx)) {
        (true, _) | (_, true) => colors.text_1,
        _ => colors.text_2,
    };
    div()
        .id(group.id(index))
        .role(Role::RadioButton)
        .aria_label(label.clone())
        .aria_toggled(if is_selected { Toggled::True } else { Toggled::False })
        .relative()
        .flex()
        .flex_1()
        .items_center()
        .justify_center()
        .h_full()
        .px(px(if glyph.is_some() { 8. } else { 12. }))
        .rounded(px(6.))
        .cursor_pointer()
        .text_color(ink)
        .when(is_selected, |choice| choice.bg(colors.surface_3))
        .map(|choice| match glyph {
            Some(glyph) => choice.child(icon(glyph)).tooltip(tooltip(label)),
            None => choice.child(strong(label).size(12.)),
        })
        .children(FocusRing::Inside.when(state.shows_focus(window, cx), cx))
        .track_pointer(state)
        .choice(group, index, cx)
        .test_support()
}
