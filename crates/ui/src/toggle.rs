use std::rc::Rc;

use gpui_kit::{
    App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt, Toggled, Window, div, prelude::FluentBuilder, px,
};

use crate::{
    control::{Handler, InteractionState, Interactive},
    icon::{Icon, icon},
    style::FocusRing,
    text::body,
    theme::{Colors, ThemeContext},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Check,
    Switch,
}

#[derive(IntoElement)]
struct Toggle {
    id: ElementId,
    shape: Shape,
    on: bool,
    label: Option<SharedString>,
    accessible_label: Option<SharedString>,
    disabled: bool,
    on_change: Option<Handler<bool>>,
}

macro_rules! toggle_control {
    ($name:ident, $shape:expr) => {
        #[derive(IntoElement)]
        pub struct $name(Toggle);

        impl $name {
            pub fn new(id: impl Into<ElementId>, on: bool) -> Self {
                Self(Toggle {
                    id: id.into(),
                    shape: $shape,
                    on,
                    label: None,
                    accessible_label: None,
                    disabled: false,
                    on_change: None,
                })
            }

            pub fn label(mut self, label: impl Into<SharedString>) -> Self {
                self.0.label = Some(label.into());
                self
            }

            pub fn accessible_label(mut self, label: impl Into<SharedString>) -> Self {
                self.0.accessible_label = Some(label.into());
                self
            }

            pub fn disabled(mut self, disabled: bool) -> Self {
                self.0.disabled = disabled;
                self
            }

            pub fn on_change(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
                self.0.on_change = Some(Rc::new(handler));
                self
            }
        }

        impl RenderOnce for $name {
            fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
                self.0
            }
        }
    };
}

toggle_control!(Checkbox, Shape::Check);
toggle_control!(Switch, Shape::Switch);

impl Toggle {
    fn mark(&self, colors: &Colors) -> impl IntoElement + use<> {
        let ink = match (self.disabled, self.on) {
            (true, _) => colors.text_3,
            (false, true) => colors.accent_ink,
            (false, false) => colors.text_2,
        };
        let knob_left = if self.on { px(17.) } else { px(3.) };
        match self.shape {
            Shape::Check => div()
                .absolute()
                .top(px(1.))
                .left(px(1.))
                .children(self.on.then(|| icon(Icon::Check).size(10.).color(ink))),
            Shape::Switch => div()
                .absolute()
                .top(px(2.))
                .left(knob_left)
                .size(px(12.))
                .rounded_full()
                .bg(ink),
        }
    }

    fn size(&self) -> (f32, f32, f32) {
        match self.shape {
            Shape::Check => (14., 14., 4.),
            Shape::Switch => (32., 18., 9.),
        }
    }
}

impl RenderOnce for Toggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.colors();
        let state = InteractionState::of(&self.id, window, cx);
        let (width, height, radius) = self.size();
        let (face, border) = match self.on {
            true => (colors.accent, colors.accent),
            false => (colors.surface_1, colors.line_strong),
        };
        let frame = div()
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(height))
            .rounded(px(radius))
            .border_1()
            .border_color(border)
            .bg(face)
            .when(self.disabled, |frame| frame.opacity(0.5))
            .child(self.mark(colors))
            .children(FocusRing::Outside.when(state.shows_focus(window, cx), cx));
        let role = match self.shape {
            Shape::Check => Role::CheckBox,
            Shape::Switch => Role::Switch,
        };
        let next = !self.on;
        div()
            .id(self.id)
            .role(role)
            .aria_toggled(if self.on { Toggled::True } else { Toggled::False })
            .when_some(self.accessible_label.or_else(|| self.label.clone()), |toggle, label| {
                toggle.aria_label(label)
            })
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .child(frame)
            .children(self.label.map(|label| body(label).size(12.5)))
            .when(self.disabled, |toggle| toggle.text_color(colors.text_3))
            .when(!self.disabled, |toggle| {
                toggle
                    .cursor_pointer()
                    .focus_stop(&state, cx)
                    .when_some(self.on_change, |toggle, handler| {
                        toggle.on_click(move |_, window, cx| {
                            cx.stop_propagation();
                            handler(&next, window, cx);
                        })
                    })
            })
            .test_support()
    }
}
