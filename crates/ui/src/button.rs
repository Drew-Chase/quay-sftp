use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, TestSupportExt, Window, div, linear_color_stop, linear_gradient,
    prelude::FluentBuilder, px, transparent_black,
};

use crate::{
    control::{Handler, InteractionState, Interactive},
    icon::{Icon, icon},
    style::FocusRing,
    text::{code_small, strong},
    theme::ThemeContext,
    tooltip::tooltip,
};

pub(crate) const CONTROL_HEIGHT: f32 = 32.;
const ICON_BUTTON_SIZE: f32 = 28.;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Normal,
    Primary,
    Danger,
    Ghost,
}

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    icon: Option<Icon>,
    shortcut: Option<SharedString>,
    tooltip: Option<SharedString>,
    kind: Kind,
    disabled: bool,
    selected: bool,
    icon_only: bool,
    wide: bool,
    on_click: Option<Handler<ClickEvent>>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            shortcut: None,
            tooltip: None,
            kind: Kind::Normal,
            disabled: false,
            selected: false,
            icon_only: false,
            wide: false,
            on_click: None,
        }
    }

    pub fn primary(mut self) -> Self {
        self.kind = Kind::Primary;
        self
    }

    pub fn danger(mut self) -> Self {
        self.kind = Kind::Danger;
        self
    }

    /// Draws no border until the pointer is over it.
    pub fn ghost(mut self) -> Self {
        self.kind = Kind::Ghost;
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn shortcut(mut self, keys: impl Into<SharedString>) -> Self {
        self.shortcut = Some(keys.into());
        self
    }

    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Shows only the icon and moves the label into the tooltip.
    pub fn icon_only(mut self, icon_only: bool) -> Self {
        self.icon_only = icon_only;
        self
    }

    /// Fills the width it is given.
    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.colors();
        let state = InteractionState::of(&self.id, window, cx);
        let hovered = state.is_hovered(cx) && !self.disabled;
        let pressed = state.is_pressed(cx) && !self.disabled;
        let ink = match (self.kind, self.selected) {
            (Kind::Primary, _) => colors.accent_ink,
            (Kind::Danger, _) => colors.danger,
            (_, true) => colors.accent,
            (Kind::Ghost, _) if !hovered => colors.text_2,
            _ => colors.text_1,
        };
        let border = match (self.kind, hovered) {
            (Kind::Primary | Kind::Ghost, _) => transparent_black(),
            (Kind::Danger, _) => colors.danger.opacity(0.4),
            (_, true) => colors.line_strong,
            (_, false) => colors.line,
        };
        let shows_label = !self.icon_only || self.icon.is_none();
        let hint = self.tooltip.or_else(|| (!shows_label).then(|| self.label.clone()));
        let gradient = linear_gradient(
            135.,
            linear_color_stop(colors.accent, 0.),
            linear_color_stop(colors.violet, 1.),
        );
        div()
            .id(self.id)
            .role(Role::Button)
            .aria_label(self.label.clone())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(7.))
            .h(px(CONTROL_HEIGHT))
            .px(px(if shows_label { 12. } else { 9. }))
            .rounded(px(8.))
            .border_1()
            .border_color(border)
            .text_color(ink)
            .map(|button| match self.kind {
                Kind::Primary => button.bg(gradient),
                Kind::Ghost if !hovered && !self.selected => button,
                _ if self.selected => button.bg(colors.accent_soft),
                _ if hovered => button.bg(colors.surface_2),
                _ => button.bg(colors.surface_1),
            })
            .when(self.wide, |button| button.w_full())
            .when(self.disabled, |button| button.opacity(0.45))
            .when(pressed || (hovered && self.kind == Kind::Primary), |button| {
                button.opacity(0.88)
            })
            .children(self.icon.map(icon))
            .when(shows_label, |button| button.child(strong(self.label).size(12.5)))
            .children(self.shortcut.map(|keys| code_small(keys).color(ink.opacity(0.6))))
            .children(FocusRing::Outside.when(state.shows_focus(window, cx), cx))
            .track_pointer(&state)
            .when(!self.disabled, |button| {
                button
                    .cursor_pointer()
                    .focus_stop(&state, cx)
                    .when_some(self.on_click, |button, handler| {
                        button.on_click(move |event, window, cx| {
                            cx.stop_propagation();
                            handler(event, window, cx);
                        })
                    })
            })
            .when_some(hint, |button, text| button.tooltip(tooltip(text)))
            .test_support()
    }
}

#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    icon: Icon,
    label: SharedString,
    size: f32,
    selected: bool,
    disabled: bool,
    color: Option<Hsla>,
    on_click: Option<Handler<ClickEvent>>,
}

impl IconButton {
    pub fn new(id: impl Into<ElementId>, icon: Icon, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            icon,
            label: label.into(),
            size: ICON_BUTTON_SIZE,
            selected: false,
            disabled: false,
            color: None,
            on_click: None,
        }
    }

    pub fn small(mut self) -> Self {
        self.size = 20.;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let is_small = self.size < ICON_BUTTON_SIZE;
        let glyph = icon(self.icon).size(if is_small { 12. } else { 15. });
        FlatButton {
            id: self.id,
            label: self.label,
            selected: self.selected,
            disabled: self.disabled,
            ink: self.color,
            has_tooltip: true,
        }
        .element(glyph.into_any_element(), self.on_click, window, cx)
        .size(px(self.size))
        .rounded(px(if is_small { 4. } else { 6. }))
    }
}

pub(crate) struct FlatButton {
    pub(crate) id: ElementId,
    pub(crate) label: SharedString,
    pub(crate) selected: bool,
    pub(crate) disabled: bool,
    pub(crate) ink: Option<Hsla>,
    pub(crate) has_tooltip: bool,
}

impl FlatButton {
    pub(crate) fn element(
        self,
        content: AnyElement,
        on_click: Option<Handler<ClickEvent>>,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui_kit::base::ObservedElement<gpui_kit::Stateful<gpui_kit::Div>> {
        let colors = cx.colors();
        let state = InteractionState::of(&self.id, window, cx);
        let hovered = state.is_hovered(cx) && !self.disabled;
        let ink = match (self.selected, hovered) {
            (true, _) => colors.accent,
            (false, true) => self.ink.unwrap_or(colors.text_1),
            (false, false) => self.ink.unwrap_or(colors.text_2),
        };
        div()
            .id(self.id)
            .role(Role::Button)
            .aria_label(self.label.clone())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .text_color(ink)
            .when(hovered, |button| button.bg(colors.surface_3))
            .when(self.selected, |button| button.bg(colors.accent_soft))
            .when(self.disabled, |button| button.opacity(0.35))
            .child(content)
            .children(FocusRing::Inside.when(state.shows_focus(window, cx), cx))
            .track_pointer(&state)
            .when(self.has_tooltip, |button| button.tooltip(tooltip(self.label)))
            .when(!self.disabled, |button| {
                button
                    .cursor_pointer()
                    .focus_stop(&state, cx)
                    .when_some(on_click, |button, handler| {
                        button.on_click(move |event, window, cx| {
                            cx.stop_propagation();
                            handler(event, window, cx);
                        })
                    })
            })
            .test_support()
    }
}
