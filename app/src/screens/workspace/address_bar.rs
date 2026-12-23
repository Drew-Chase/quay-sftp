use gpui_kit::{
    Context, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement,
    Styled, Subscription, Window,
    component::input::{Escape, InputEvent, InputState, SelectAll},
    div,
    prelude::FluentBuilder,
    px,
};
use quay_core::RemotePath;
use quay_ui::{prelude::*, text_field::text_state};

use crate::commands::{self, EditPath, OpenPalette};

/// Longer paths show only their end.
const MOST_PARTS: usize = 5;

pub enum AddressEvent {
    Go(RemotePath),
    /// Editing ended without a new folder.
    Left,
}

/// The open folder in the title bar: its parts to click on, or a field to type in.
pub struct AddressBar {
    path: RemotePath,
    home: RemotePath,
    input: Entity<InputState>,
    is_editing: bool,
    _events: Subscription,
}

impl EventEmitter<AddressEvent> for AddressBar {}

impl AddressBar {
    pub fn new(home: RemotePath, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = text_state("", "Folder on the server", window, cx);
        let events = cx.subscribe_in(&input, window, |bar, input, event: &InputEvent, _, cx| match event {
            InputEvent::PressEnter { .. } => {
                let typed = input.read(cx).value();
                bar.is_editing = false;
                cx.emit(match typed.trim() {
                    "" => AddressEvent::Left,
                    typed => AddressEvent::Go(resolve(typed, &bar.path, &bar.home)),
                });
                cx.notify();
            }
            InputEvent::Blur => {
                bar.is_editing = false;
                cx.notify();
            }
            _ => {}
        });
        Self {
            path: home.clone(),
            home,
            input,
            is_editing: false,
            _events: events,
        }
    }

    pub fn show(&mut self, path: RemotePath, cx: &mut Context<Self>) {
        if self.path != path {
            self.path = path;
            cx.notify();
        }
    }

    pub fn edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_editing = true;
        let text = self.path.as_str().to_owned();
        self.input.update(cx, |input, cx| {
            input.set_value(text, window, cx);
            input.focus(window, cx);
        });
        window.defer(cx, |window, cx| window.dispatch_action(Box::new(SelectAll), cx));
        cx.notify();
    }
}

/// Like `cd`: absolute, below the open folder, or below the start folder with `~`.
fn resolve(typed: &str, current: &RemotePath, home: &RemotePath) -> RemotePath {
    if typed.starts_with('/') {
        return RemotePath::new(typed);
    }
    match typed.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => RemotePath::new(&format!("{home}{rest}")),
        _ => RemotePath::new(&format!("{current}/{typed}")),
    }
}

impl Render for AddressBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.colors();
        if self.is_editing {
            let field = TextField::new(&self.input)
                .accessible_label("Folder on the server")
                .icon(Icon::Folder);
            return div()
                .id("address")
                .w_full()
                .capture_action(cx.listener(|bar, _: &Escape, _, cx| {
                    cx.stop_propagation();
                    bar.is_editing = false;
                    cx.emit(AddressEvent::Left);
                    cx.notify();
                }))
                .child(field);
        }
        let trail = self.path.trail();
        let hidden = trail.len().saturating_sub(MOST_PARTS);
        let last = trail.len() - 1;
        let parts = trail.into_iter().enumerate().skip(hidden).map(|(index, path)| {
            let name = if path.is_root() {
                "/".to_owned()
            } else {
                path.name().to_owned()
            };
            let needs_slash = index > 1 && index > hidden;
            let text = code(name).truncate();
            let text = if index == last {
                text.bold().color(colors.text_1)
            } else {
                text.color(colors.text_3)
            };
            line()
                .gap(px(3.))
                .when(index != last, |part| part.flex_none())
                .when(needs_slash, |part| part.child(code("/").color(colors.text_3)))
                .child(
                    div()
                        .id(("part", index))
                        .aria_label(path.as_str().to_owned())
                        .keyboard_stop(("part", index), window, cx)
                        .min_w_0()
                        .px(px(2.))
                        .rounded(px(4.))
                        .cursor_pointer()
                        .hover(|part| part.bg(colors.surface_3))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.stop_propagation();
                            cx.emit(AddressEvent::Go(path.clone()));
                        }))
                        .child(text),
                )
        });
        let parts = parts.collect::<Vec<_>>();
        let keys = commands::shortcut_text(&OpenPalette).unwrap_or_default();
        div()
            .id("address")
            .aria_label("Go to folder")
            .keyboard_stop("address", window, cx)
            .flex()
            .items_center()
            .w_full()
            .h(px(28.))
            .px(px(10.))
            .gap(px(6.))
            .rounded(px(7.))
            .border_1()
            .border_color(colors.line)
            .bg(colors.surface_1)
            .overflow_hidden()
            .cursor_text()
            .on_click(|_, window, cx| window.dispatch_action(Box::new(EditPath), cx))
            .child(icon(Icon::Folder).size(13.).color(colors.text_3))
            .when(hidden > 0, |bar| bar.child(code("…").color(colors.text_3)))
            .children(parts)
            .child(spacer())
            .child(code_small(keys).color(colors.text_3))
    }
}

#[cfg(test)]
#[path = "../../../tests/screens/workspace/address_bar.rs"]
mod tests;
