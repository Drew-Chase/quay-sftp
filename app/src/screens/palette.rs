mod fuzzy;
mod items;
mod search;

use gpui_kit::{
    Context, DismissEvent, Entity, EventEmitter, Focusable, InteractiveElement, IntoElement, ParentElement, Render,
    ScrollHandle, StatefulInteractiveElement, Styled, Subscription, Window,
    component::input::{Enter, Escape, InputEvent, InputState, MoveDown, MoveUp},
    div,
    prelude::FluentBuilder,
    px,
};
use quay_core::{Profile, RemotePath};
use quay_storage::Uuid;
use quay_ui::{prelude::*, text_field::text_state};

use crate::commands::{self, Command};
use items::{Item, Target, command_items, connection_items, folder_items, typed_folder};
use search::{Section, child_index, search};

const WIDTH: f32 = 600.;
const RESULTS_HEIGHT: f32 = 340.;

pub enum PaletteEvent {
    Folder(RemotePath),
    Connection(Uuid),
}

/// Finds folders, connections and commands by typing a part of their names.
pub struct Palette {
    input: Entity<InputState>,
    commands: Vec<Command>,
    known: Vec<Item>,
    items: Vec<Item>,
    sections: Vec<Section>,
    is_connected: bool,
    selected: usize,
    scroll: ScrollHandle,
    _typed: Subscription,
}

impl EventEmitter<PaletteEvent> for Palette {}
impl EventEmitter<DismissEvent> for Palette {}

impl Palette {
    /// `folders` are the places on the connected server. Without a server, saved connections are offered.
    pub fn new(
        folders: Option<Vec<RemotePath>>,
        profiles: &[Profile],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let hint = match folders {
            Some(_) => "Type a folder or search for a command",
            None => "Search connections and commands",
        };
        let input = text_state("", hint, window, cx);
        let focus = input.read(cx).focus_handle(cx);
        window.defer(cx, move |window, cx| focus.focus(window, cx));
        let typed = cx.subscribe_in(&input, window, |palette: &mut Self, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                palette.refresh(cx);
            }
        });
        let commands = commands::all();
        let is_connected = folders.is_some();
        let mut known = match folders {
            Some(folders) => folder_items(&folders),
            None => connection_items(profiles),
        };
        known.extend(command_items(&commands, is_connected));
        let mut palette = Self {
            input,
            commands,
            known,
            items: Vec::new(),
            sections: Vec::new(),
            is_connected,
            selected: 0,
            scroll: ScrollHandle::new(),
            _typed: typed,
        };
        palette.refresh(cx);
        palette
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let query = self.input.read(cx).value();
        let typed = typed_folder(&query).filter(|_| self.is_connected);
        self.items = typed.into_iter().chain(self.known.iter().cloned()).collect();
        self.sections = search(&query, &self.items);
        self.selected = 0;
        self.scroll.scroll_to_item(0);
        cx.notify();
    }

    fn shown(&self) -> Vec<usize> {
        let hits = self.sections.iter().flat_map(|section| section.hits.iter());
        hits.copied().collect()
    }

    fn move_selection(&mut self, step: isize, cx: &mut Context<Self>) {
        let count = self.shown().len();
        if count > 0 {
            self.selected = self.selected.saturating_add_signed(step).min(count - 1);
            self.scroll.scroll_to_item(child_index(&self.sections, self.selected));
        }
        cx.notify();
    }

    fn choose(&mut self, position: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(&index) = self.shown().get(position) else {
            return;
        };
        cx.emit(DismissEvent);
        match self.items[index].target.clone() {
            Target::Folder(folder) => cx.emit(PaletteEvent::Folder(folder)),
            Target::Connection(id) => cx.emit(PaletteEvent::Connection(id)),
            Target::Command(command) => {
                let action = self.commands[command].action.boxed_clone();
                // The focus returns first, because commands act where it is.
                window.defer(cx, move |window, cx| window.dispatch_action(action, cx));
            }
        }
    }

    fn results(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = cx.colors();
        let mut position = 0;
        let mut list = column()
            .id("palette-results")
            .gap(px(0.))
            .px(px(8.))
            .pb(px(8.))
            .max_h(px(RESULTS_HEIGHT))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .when(self.sections.is_empty(), |list| {
                list.child(div().p(px(10.)).child(note("No matches").color(colors.text_3)))
            });
        for section in &self.sections {
            list = list.child(
                div()
                    .px(px(8.))
                    .pt(px(10.))
                    .pb(px(4.))
                    .child(caption(section.group.title())),
            );
            for &index in &section.hits {
                list = list.child(self.row(&self.items[index], position, cx));
                position += 1;
            }
        }
        list
    }

    fn row(&self, item: &Item, position: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = cx.colors();
        let is_selected = position == self.selected;
        div()
            .id(("palette-result", position))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .h(px(32.))
            .px(px(8.))
            .rounded(px(6.))
            .cursor_pointer()
            .aria_label(item.label.clone())
            .when(is_selected, |row| row.bg(colors.accent_soft))
            .when(!is_selected, |row| row.hover(|row| row.bg(colors.surface_2)))
            .on_click(cx.listener(move |palette, _, window, cx| palette.choose(position, window, cx)))
            .child(icon(item.icon).color(if is_selected { colors.accent } else { colors.text_3 }))
            .child(div().flex_1().min_w_0().child(body(item.label.clone()).truncate()))
            .child(code_small(item.detail.clone()).truncate().color(colors.text_3))
    }
}

impl Render for Palette {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let quiet = cx.colors().text_3;
        let field = TextField::new(&self.input)
            .accessible_label("Search")
            .icon(Icon::Search);
        let dialog = Dialog::new("palette", "Search")
            .without_header()
            .width(WIDTH)
            .on_close(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)))
            .child(div().p(px(12.)).child(field))
            .child(self.results(cx))
            .footer(note("Up and down move").color(quiet))
            .footer(note("Enter opens").color(quiet))
            .footer(note("Esc closes").color(quiet));
        div()
            .capture_action(cx.listener(|palette, _: &MoveUp, _, cx| {
                palette.move_selection(-1, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|palette, _: &MoveDown, _, cx| {
                palette.move_selection(1, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|palette, _: &Enter, window, cx| {
                palette.choose(palette.selected, window, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|_, _: &Escape, _, cx| {
                cx.emit(DismissEvent);
                cx.stop_propagation();
            }))
            .child(dialog)
    }
}
