use std::any::Any;
use std::cell::Cell;
use std::collections::BTreeSet;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::{
    AnyElement, App, AppContext, ClickEvent, Context, Div, Entity, EntityId, ExternalPaths, FocusHandle, Hsla,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ParentElement, Pixels, Point, Render,
    ScrollStrategy, SharedString, Stateful, StatefulInteractiveElement, StyleRefinement, Styled,
    UniformListScrollHandle, Window, canvas, div, point, prelude::FluentBuilder, px, uniform_list,
};
use quay_core::{Entry, EntryKind, RemotePath};
use quay_storage::FileView;
use quay_ui::{file_badge::FileBadge, prelude::*};

use crate::format;
use crate::session::listing::{Column, Listing, Pick, Row};

const ROW_HEIGHT: f32 = 30.;
const TILE_WIDTH: f32 = 116.;
const TILE_HEIGHT: f32 = 92.;
const INDENT: f32 = 18.;
const PAGE: isize = 12;
/// Letters typed after a longer pause start a new name.
const TYPING_PAUSE: Duration = Duration::from_millis(900);

/// Files that are being dragged inside the app.
#[derive(Clone)]
pub enum DraggedFiles {
    Remote {
        session: EntityId,
        /// The folders the entries are in, with the entries.
        groups: Rc<Vec<(RemotePath, Vec<Entry>)>>,
    },
    Local(Rc<Vec<PathBuf>>),
}

impl DraggedFiles {
    fn label(&self) -> String {
        let (count, first) = match self {
            Self::Remote { groups, .. } => {
                let mut entries = groups.iter().flat_map(|(_, entries)| entries);
                let first = entries.next().map(|entry| entry.name.clone());
                (1 + entries.count(), first)
            }
            Self::Local(paths) => {
                let first = paths.first().and_then(|path| path.file_name());
                (paths.len(), first.map(|name| name.to_string_lossy().into_owned()))
            }
        };
        match count {
            0 | 1 => first.unwrap_or_default(),
            count => format::count(count, "item"),
        }
    }
}

struct DragLabel(SharedString, Point<Pixels>);

impl Render for DragLabel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let label = div()
            .px(px(12.))
            .py(px(6.))
            .text_color(cx.colors().text_1)
            .floating(cx)
            .border_color(cx.colors().accent)
            .child(body(self.0.clone()).size(12.));
        div().pl(self.1.x + px(12.)).pt(self.1.y + px(8.)).child(label)
    }
}

/// What the list remembers between frames.
pub struct ListState {
    pub focus: FocusHandle,
    scroll: UniformListScrollHandle,
    width: Rc<Cell<Pixels>>,
    pressed_row: bool,
    /// The beginning of a name that is being typed, and when its last letter came.
    typed: Option<(String, Instant)>,
    /// The dragged selection and the selection it was made from.
    selection_drag: Option<(Rc<BTreeSet<String>>, DraggedFiles)>,
}

impl ListState {
    pub fn new(focus: FocusHandle) -> Self {
        Self {
            focus,
            scroll: UniformListScrollHandle::new(),
            width: Rc::default(),
            pressed_row: false,
            typed: None,
            selection_drag: None,
        }
    }

    fn typed_recently(&self) -> Option<&str> {
        let (text, time) = self.typed.as_ref()?;
        (time.elapsed() < TYPING_PAUSE).then_some(text)
    }

    pub fn width(&self) -> Pixels {
        self.width.get()
    }

    pub fn scroll_to_top(&self) {
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }
}

/// A panel that shows a [`Listing`], on the server or on this computer.
pub trait Browse: Render {
    fn listing(&self) -> &Listing;
    fn listing_mut(&mut self) -> &mut Listing;
    fn list_state(&mut self) -> &mut ListState;
    fn columns(&self) -> &'static [Column];
    fn view(&self, cx: &App) -> FileView;
    fn open_row(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>);
    fn toggle_folder(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>);
    fn menu(&self, this: &Entity<Self>, cx: &App) -> Menu;
    fn dragged(&self, rows: &[Row], cx: &mut Context<Self>) -> DraggedFiles;
    fn can_drop(&self, dragged: &DraggedFiles, cx: &App) -> bool;
    /// `onto` is the folder under the pointer, or nothing for the listed folder.
    fn drop_files(&mut self, dragged: &DraggedFiles, onto: Option<&Row>, window: &mut Window, cx: &mut Context<Self>);
    fn drop_external(&mut self, paths: &[PathBuf], onto: Option<&Row>, window: &mut Window, cx: &mut Context<Self>);
}

/// The columns that fit. The less important ones go first.
fn fitting_columns(all: &[Column], width: Pixels) -> Vec<Column> {
    let needed = |column: Column| match column {
        Column::Name => 0.,
        Column::Size => 330.,
        Column::Modified => 460.,
        Column::Permissions => 580.,
        Column::Owner => 690.,
    };
    let is_unknown = width == px(0.);
    let fits = |column: &Column| is_unknown || width >= px(needed(*column));
    all.iter().copied().filter(fits).collect()
}

fn column_width(column: Column) -> f32 {
    match column {
        Column::Name => 0.,
        Column::Size => 90.,
        Column::Modified => 130.,
        Column::Permissions => 100.,
        Column::Owner => 90.,
    }
}

pub fn file_list<B: Browse>(browser: &mut B, window: &mut Window, cx: &mut Context<B>) -> AnyElement {
    let view = browser.view(cx);
    let this = cx.entity();
    let state = browser.list_state();
    let (focus, scroll, width) = (state.focus.clone(), state.scroll.clone(), state.width.clone());
    let columns = fitting_columns(browser.columns(), width.get());
    let count = browser.listing().rows().len();
    let is_focused = focus.contains_focused(window, cx);
    let per_line = match view {
        FileView::Grid => ((width.get().as_f32() - 16.) / TILE_WIDTH).floor().max(1.) as usize,
        FileView::List | FileView::Tree => 1,
    };
    let all_columns = browser.columns();
    let measure = {
        let this = this.downgrade();
        canvas(
            move |bounds, _, cx| {
                let before = width.replace(bounds.size.width);
                let changes = match view {
                    FileView::Grid => before != bounds.size.width,
                    _ => fitting_columns(all_columns, before) != fitting_columns(all_columns, bounds.size.width),
                };
                if changes {
                    let this = this.clone();
                    cx.defer(move |cx| drop(this.update(cx, |_, cx| cx.notify())));
                }
            },
            |_, _, _, _| (),
        )
        .absolute()
        .inset_0()
    };
    let shown_columns = columns.clone();
    let rows = cx.processor(move |browser: &mut B, range: Range<usize>, _, cx| {
        range
            .map(|line| match view {
                FileView::Grid => tile_line(browser, line, per_line, is_focused, cx).into_any_element(),
                _ => file_row(browser, line, view, &shown_columns, is_focused, cx).into_any_element(),
            })
            .collect::<Vec<_>>()
    });
    let list = uniform_list("rows", count.div_ceil(per_line), rows)
        .track_scroll(&scroll)
        .size_full();
    let clear = |browser: &mut B, _: &MouseDownEvent, _: &mut Window, cx: &mut Context<B>| {
        let pressed_row = std::mem::take(&mut browser.list_state().pressed_row);
        if !pressed_row {
            browser.listing_mut().clear_selection();
            cx.notify();
        }
    };
    let highlight = cx.colors().accent;
    let menu_for = this.clone();
    let area = div().flex_1().min_h_0().child(list);
    let is_grid = view == FileView::Grid;
    let line_height = if is_grid { TILE_HEIGHT } else { ROW_HEIGHT };
    let cursor_line = browser.listing().cursor().map(|cursor| cursor / per_line);
    let below_cursor = move |_: &App| {
        let rows = scroll.0.borrow().base_handle.clone();
        let line = cursor_line? as f32 + 1.;
        let down = px(line * line_height) + rows.offset().y;
        let down = down.clamp(px(0.), rows.bounds().size.height);
        Some(rows.bounds().origin + point(px(40.), down))
    };
    let shows_focus = is_focused && cursor_line.is_none() && window.last_input_was_keyboard();
    let area = div()
        .id("file-list")
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .size_full()
        .track_focus(&focus.tab_index(0).tab_stop(true))
        .on_mouse_down(MouseButton::Left, cx.listener(clear))
        .on_key_down(cx.listener(move |browser, event, window, cx| {
            on_key(browser, event, per_line as isize, window, cx);
        }))
        .can_drop(accepts::<B>(cx))
        .drag_over::<DraggedFiles>(move |style, _, _, _| style.bg(highlight.opacity(0.06)))
        .drag_over::<ExternalPaths>(move |style, _, _, _| style.bg(highlight.opacity(0.06)))
        .on_drop(cx.listener(|browser, dragged: &DraggedFiles, window, cx| {
            browser.drop_files(dragged, None, window, cx);
        }))
        .on_drop(cx.listener(|browser, paths: &ExternalPaths, window, cx| {
            browser.drop_external(paths.paths(), None, window, cx);
        }))
        .child(measure)
        .when(!is_grid, |area| area.child(header(browser, &columns, cx)))
        .child(area)
        .when(shows_focus, |area| {
            area.child(div().absolute().inset_0().border_1().border_color(highlight))
        });
    ContextMenu::new("files-menu", move |_, cx| menu_for.read(cx).menu(&menu_for, cx))
        .key_position(below_cursor)
        .flex_1()
        .min_h_0()
        .child(area)
        .into_any_element()
}

fn header<B: Browse>(browser: &B, columns: &[Column], cx: &mut Context<B>) -> impl IntoElement + use<B> {
    let colors = cx.colors();
    let listing = browser.listing();
    let (sorted, is_descending) = (listing.column(), listing.is_descending());
    let count = listing.selected_keys().len();
    let is_all = count > 0 && count == listing.rows().len();
    let select = div()
        .id("select-all")
        .child(tick(is_all, count > 0, colors.text_4, cx))
        .cursor_pointer()
        .on_click(cx.listener(move |browser, _, _, cx| {
            match is_all {
                true => browser.listing_mut().clear_selection(),
                false => browser.listing_mut().select_all(),
            }
            cx.notify();
        }));
    let titles = columns.iter().map(|column| {
        let column = *column;
        let is_sorted = column == sorted;
        let ink = if is_sorted { colors.accent } else { colors.text_3 };
        let mark = if is_descending { Icon::ChevronDown } else { Icon::Up };
        cell(column)
            .id(column.title())
            .flex()
            .items_center()
            .gap(px(4.))
            .cursor_pointer()
            .child(caption(column.title()).color(ink))
            .when(is_sorted, |title| title.child(icon(mark).size(10.).color(ink)))
            .on_click(cx.listener(move |browser, _, _, cx| {
                browser.listing_mut().sort_by(column);
                cx.notify();
            }))
    });
    line()
        .flex_none()
        .h(px(ROW_HEIGHT))
        .px(px(12.))
        .gap(px(10.))
        .bg(colors.surface_0)
        .line_below(cx)
        .child(select)
        .child(div().w(px(18.)).flex_none())
        .children(titles)
}

fn cell(column: Column) -> Div {
    match column {
        Column::Name => div().flex_1().min_w_0(),
        column => div().flex_none().w(px(column_width(column))),
    }
}

fn tick(is_on: bool, is_partly: bool, line_color: Hsla, cx: &App) -> Div {
    let colors = cx.colors();
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(14.))
        .rounded(px(4.))
        .border_1()
        .border_color(if is_on || is_partly { colors.accent } else { line_color })
        .when(is_on, |tick| {
            tick.bg(colors.accent)
                .child(icon(Icon::Check).size(10.).color(colors.accent_ink))
        })
        .when(is_partly && !is_on, |tick| {
            tick.child(div().w(px(6.)).h(px(2.)).bg(colors.accent))
        })
}

fn badge(entry: &Entry) -> FileBadge {
    match entry.kind {
        EntryKind::Folder => FileBadge::folder(),
        EntryKind::Link { .. } => FileBadge::link(),
        EntryKind::File | EntryKind::Other => FileBadge::file(&entry.name),
    }
}

fn text_of(column: Column, entry: &Entry) -> String {
    let missing = || "—".to_owned();
    match column {
        Column::Name => entry.name.clone(),
        Column::Size if entry.is_folder() => missing(),
        Column::Size => entry.size.map_or_else(missing, format::size),
        Column::Modified => entry.modified.map_or_else(missing, format::date),
        Column::Permissions => entry
            .permissions
            .map_or_else(missing, |permissions| permissions.to_string()),
        Column::Owner => entry.owner.clone().unwrap_or_else(missing),
    }
}

fn file_row<B: Browse>(
    browser: &mut B,
    index: usize,
    view: FileView,
    columns: &[Column],
    is_focused: bool,
    cx: &mut Context<B>,
) -> impl IntoElement + use<B> {
    let colors = cx.colors();
    let listing = browser.listing();
    let row = listing.rows()[index].clone();
    let is_selected = listing.selected_keys().contains(&row.key);
    let is_cursor = is_focused && listing.cursor() == Some(index);
    let is_folder = row.entry.is_folder();
    let toggle = cx.listener(move |browser, _: &ClickEvent, _, cx| {
        let toggles = Pick {
            toggles: true,
            extends: false,
        };
        browser.listing_mut().pick(index, toggles);
        cx.notify();
    });
    let check = div()
        .id("check")
        .child(tick(is_selected, false, colors.line_strong, cx))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|browser, _, _, cx| {
                browser.list_state().pressed_row = true;
                cx.stop_propagation();
            }),
        )
        .on_click(toggle);
    let arrow = (view == FileView::Tree).then(|| {
        let mark = if row.is_expanded {
            Icon::ChevronDown
        } else {
            Icon::ChevronRight
        };
        let arrow = div().id("arrow").flex_none().size(px(14.));
        if !is_folder {
            return arrow;
        }
        arrow
            .cursor_pointer()
            .child(icon(mark).size(12.).color(colors.text_3))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|browser, _, _, cx| {
                    browser.list_state().pressed_row = true;
                    cx.stop_propagation();
                }),
            )
            .on_click(cx.listener(move |browser, _, window, cx| {
                browser.toggle_folder(index, window, cx);
                cx.stop_propagation();
            }))
    });
    let name = match is_folder {
        true => strong(row.entry.name.clone()),
        false => body(row.entry.name.clone()).color(colors.text_2),
    };
    let cells = columns.iter().map(|column| match column {
        Column::Name => cell(Column::Name).child(name.clone().truncate()).into_any_element(),
        column => cell(*column)
            .child(
                code(text_of(*column, &row.entry))
                    .size(11.5)
                    .truncate()
                    .color(colors.text_3),
            )
            .into_any_element(),
    });
    let line = div()
        .id(("row", index))
        .flex()
        .items_center()
        .w_full()
        .h(px(ROW_HEIGHT))
        .px(px(12.))
        .gap(px(10.))
        .border_b_1()
        .border_color(colors.text_1.opacity(0.03))
        .when(is_selected, |line| line.bg(colors.accent_soft))
        .when(!is_selected, |line| line.hover(|line| line.bg(colors.surface_1)))
        .selection_bar(is_cursor, cx)
        .child(check)
        .when(row.depth > 0, |line| {
            line.child(div().flex_none().w(px(row.depth as f32 * INDENT - 10.)))
        })
        .children(arrow)
        .child(badge(&row.entry).size(18.))
        .children(cells);
    let dragged = dragged_with(browser, &row, cx);
    with_mouse(line, index, row, dragged, cx)
}

fn tile_line<B: Browse>(
    browser: &mut B,
    line_index: usize,
    per_line: usize,
    is_focused: bool,
    cx: &mut Context<B>,
) -> impl IntoElement + use<B> {
    let colors = cx.colors();
    let count = browser.listing().rows().len();
    let first = line_index * per_line;
    let tiles = (first..count.min(first + per_line)).map(|index| {
        let listing = browser.listing();
        let row = listing.rows()[index].clone();
        let is_selected = listing.selected_keys().contains(&row.key);
        let is_cursor = is_focused && listing.cursor() == Some(index);
        let border = match (is_selected, is_cursor) {
            (_, true) => colors.accent,
            (true, false) => colors.accent.opacity(0.4),
            (false, false) => gpui_kit::transparent_black(),
        };
        let tile = div()
            .id(("tile", index))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .w(px(TILE_WIDTH - 6.))
            .h(px(TILE_HEIGHT - 6.))
            .p(px(10.))
            .rounded(px(8.))
            .border_1()
            .border_color(border)
            .when(is_selected, |tile| tile.bg(colors.accent_soft))
            .when(!is_selected, |tile| tile.hover(|tile| tile.bg(colors.surface_1)))
            .child(badge(&row.entry).size(36.))
            .child(
                div()
                    .w_full()
                    .text_center()
                    .child(body(row.entry.name.clone()).size(12.).truncate()),
            );
        let dragged = dragged_with(browser, &row, cx);
        with_mouse(tile, index, row, dragged, cx)
    });
    line()
        .h(px(TILE_HEIGHT))
        .px(px(8.))
        .gap(px(6.))
        .children(tiles.collect::<Vec<_>>())
}

/// Selecting, opening, dragging and dropping, the same for rows and tiles.
fn with_mouse<B: Browse>(
    element: Stateful<Div>,
    index: usize,
    row: Row,
    dragged: DraggedFiles,
    cx: &mut Context<B>,
) -> Stateful<Div> {
    let highlight = cx.colors().accent;
    let element = element
        .aria_label(row.entry.name.clone())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |browser, event: &MouseDownEvent, _, cx| {
                browser.list_state().pressed_row = true;
                let pick = pick_of(event.modifiers, cx);
                let listing = browser.listing_mut();
                let is_selected = listing
                    .rows()
                    .get(index)
                    .is_some_and(|row| listing.selected_keys().contains(&row.key));
                // A selected row may be the start of a drag, so it is only picked alone on release.
                if !is_selected || pick != Pick::default() {
                    listing.pick(index, pick);
                    cx.notify();
                }
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |browser, _, window, cx| {
                browser.list_state().focus.clone().focus(window, cx);
                browser.listing_mut().pick_for_menu(index);
                cx.notify();
            }),
        )
        .on_click(cx.listener(move |browser, event: &ClickEvent, window, cx| {
            if pick_of(event.modifiers(), cx) != Pick::default() {
                return;
            }
            browser.listing_mut().pick(index, Pick::default());
            if event.click_count() == 2 {
                browser.open_row(index, window, cx);
            }
            cx.notify();
        }))
        .on_drag(dragged, |dragged, offset, _, cx| {
            let label = dragged.label();
            cx.new(|_| DragLabel(label.into(), offset))
        });
    if !row.entry.is_folder() {
        return element;
    }
    let (onto, onto_external) = (row.clone(), row);
    let over = move |style: StyleRefinement| style.bg(highlight.opacity(0.22));
    element
        .can_drop(accepts::<B>(cx))
        .drag_over::<DraggedFiles>(move |style, _, _, _| over(style))
        .drag_over::<ExternalPaths>(move |style, _, _, _| over(style))
        .on_drop(cx.listener(move |browser, dragged: &DraggedFiles, window, cx| {
            cx.stop_propagation();
            browser.drop_files(dragged, Some(&onto), window, cx);
        }))
        .on_drop(cx.listener(move |browser, paths: &ExternalPaths, window, cx| {
            cx.stop_propagation();
            browser.drop_external(paths.paths(), Some(&onto_external), window, cx);
        }))
}

fn accepts<B: Browse>(cx: &Context<B>) -> impl Fn(&dyn Any, &mut Window, &mut App) -> bool + use<B> {
    let browser = cx.weak_entity();
    move |value, _, cx| {
        let Some(dragged) = value.downcast_ref::<DraggedFiles>() else {
            return value.is::<ExternalPaths>();
        };
        browser
            .upgrade()
            .is_some_and(|browser| browser.read(cx).can_drop(dragged, cx))
    }
}

/// The whole selection when the row is part of it, and only the row otherwise.
fn dragged_with<B: Browse>(browser: &mut B, row: &Row, cx: &mut Context<B>) -> DraggedFiles {
    let selected = browser.listing().selected_keys().clone();
    if !selected.contains(&row.key) {
        return browser.dragged(std::slice::from_ref(row), cx);
    }
    if let Some((of, dragged)) = &browser.list_state().selection_drag
        && Rc::ptr_eq(of, &selected)
    {
        return dragged.clone();
    }
    let rows = browser.listing().selected_top();
    let dragged = browser.dragged(&rows, cx);
    browser.list_state().selection_drag = Some((selected, dragged.clone()));
    dragged
}

fn pick_of(modifiers: gpui_kit::Modifiers, cx: &App) -> Pick {
    Pick {
        toggles: modifiers.secondary(cx),
        extends: modifiers.shift,
    }
}

fn on_key<B: Browse>(browser: &mut B, event: &KeyDownEvent, per_line: isize, window: &mut Window, cx: &mut Context<B>) {
    let modifiers = event.keystroke.modifiers;
    if modifiers.alt {
        return;
    }
    let listing = browser.listing_mut();
    let key = event.keystroke.key.as_str();
    if modifiers.secondary(cx) && !matches!(key, "up" | "down" | "space") {
        return;
    }
    let step = match key {
        "up" => -per_line,
        "down" => per_line,
        "left" if per_line > 1 => -1,
        "right" if per_line > 1 => 1,
        "pageup" => -PAGE * per_line,
        "pagedown" => PAGE * per_line,
        "home" => isize::MIN / 2,
        "end" => isize::MAX / 2,
        "enter" | "left" | "right" => {
            let Some(index) = listing.cursor() else { return };
            let row = &listing.rows()[index];
            let toggles = row.entry.is_folder() && row.is_expanded == (key == "left");
            cx.stop_propagation();
            match key {
                "enter" => browser.open_row(index, window, cx),
                _ if toggles && browser.view(cx) == FileView::Tree => browser.toggle_folder(index, window, cx),
                _ => {}
            }
            return;
        }
        "space" if browser.list_state().typed_recently().is_none() => {
            let Some(index) = browser.listing().cursor() else {
                return;
            };
            let toggles = Pick {
                toggles: true,
                extends: false,
            };
            browser.listing_mut().pick(index, toggles);
            cx.stop_propagation();
            cx.notify();
            return;
        }
        _ => return type_name(browser, event, per_line, cx),
    };
    cx.stop_propagation();
    match modifiers.secondary(cx) {
        true => listing.step_cursor(step),
        false => listing.move_cursor(step, modifiers.shift),
    }
    show_cursor(browser, per_line, cx);
}

/// Jumps to the file whose name is typed.
fn type_name<B: Browse>(browser: &mut B, event: &KeyDownEvent, per_line: isize, cx: &mut Context<B>) {
    let modifiers = event.keystroke.modifiers;
    let text = event.keystroke.key_char.as_deref().unwrap_or_default();
    let is_text = !text.is_empty() && !text.chars().any(char::is_control);
    if !is_text || modifiers.control || modifiers.platform {
        return;
    }
    cx.stop_propagation();
    let state = browser.list_state();
    let beginning = state.typed_recently().unwrap_or_default().to_owned() + text;
    state.typed = Some((beginning.clone(), Instant::now()));
    browser.listing_mut().pick_beginning(&beginning);
    show_cursor(browser, per_line, cx);
}

fn show_cursor<B: Browse>(browser: &mut B, per_line: isize, cx: &mut Context<B>) {
    if let Some(index) = browser.listing().cursor() {
        let line = index / per_line.max(1) as usize;
        let scroll = &browser.list_state().scroll;
        scroll.scroll_to_item(line, ScrollStrategy::Nearest);
    }
    cx.notify();
}

#[cfg(test)]
#[path = "../../../tests/screens/workspace/file_list.rs"]
mod tests;
