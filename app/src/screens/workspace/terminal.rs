mod colors;
mod view;

use gpui_kit::{
    App, Bounds, ClipboardItem, Context, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement, Pixels,
    Point, Render, ScrollEvent, SharedString, Styled, Subscription, Task, UTF16Selection, Window,
    base::dock::{Panel, PanelEvent},
    div, px,
};
use quay_core::RemotePath;
use quay_sftp::{Shell, ShellEvent, ShellInput};
use quay_terminal::{Cell, Key, Notice, SelectBy, Terminal};
use quay_ui::{dock::PanelFace, empty_state::EmptyState, prelude::*};
use tokio::sync::mpsc::UnboundedSender;

use crate::commands::{self, CopySelection, PasteText};
use crate::screens::sentence;
use crate::session::{Session, SessionEvent};
use view::{Metrics, terminal_view};

const PADDING: Point<Pixels> = Point { x: px(16.), y: px(12.) };

enum State {
    /// Waits for the first drawing, which tells how large the terminal is.
    New,
    Opening,
    Running(UnboundedSender<ShellInput>),
    Ended(String),
}

/// A shell on the server.
pub struct TerminalPanel {
    session: Entity<Session>,
    terminal: Terminal,
    state: State,
    title: String,
    /// The folder to change to once the shell has started.
    folder: Option<RemotePath>,
    focus: FocusHandle,
    metrics: Metrics,
    is_selecting: bool,
    /// Text that an input method is still composing.
    composing: String,
    reading: Option<Task<()>>,
    scrolled: f32,
    _events: Subscription,
}

impl EventEmitter<PanelEvent> for TerminalPanel {}

impl TerminalPanel {
    pub fn new(session: Entity<Session>, folder: Option<RemotePath>, cx: &mut Context<Self>) -> Self {
        Self {
            _events: cx.subscribe(&session, |panel: &mut Self, _, event, cx| match event {
                SessionEvent::Lost if panel.has_shell(cx) => {
                    panel.state = State::Ended("The connection was lost.".to_owned());
                    panel.reading = None;
                    cx.notify();
                }
                _ => {}
            }),
            session,
            terminal: Terminal::new(80, 24),
            state: State::New,
            title: String::new(),
            folder,
            focus: cx.focus_handle(),
            metrics: Metrics::default(),
            is_selecting: false,
            composing: String::new(),
            reading: None,
            scrolled: 0.,
        }
    }

    fn has_shell(&self, cx: &App) -> bool {
        self.session.read(cx).profile().protocol.has_shell()
    }

    /// Called while drawing, with the size the panel turned out to have.
    fn measured(&mut self, metrics: Metrics, cx: &mut Context<Self>) {
        self.metrics = metrics;
        let (columns, rows) = metrics.grid();
        let changed = self.terminal.resize(columns, rows);
        match &self.state {
            State::New => self.open(cx),
            State::Running(input) if changed => {
                let _ = input.send(ShellInput::Resize {
                    columns: columns as u32,
                    rows: rows as u32,
                });
                cx.notify();
            }
            _ if changed => cx.notify(),
            _ => {}
        }
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        let Some(ssh) = self.session.read(cx).ssh() else { return };
        self.state = State::Opening;
        let (columns, rows) = self.terminal.size();
        let opening = self
            .session
            .read(cx)
            .services()
            .run(async move { ssh.shell(columns as u32, rows as u32).await });
        self.reading = Some(cx.spawn(async move |panel, cx| {
            let Shell { input, mut events } = match opening.await {
                Ok(shell) => shell,
                Err(error) => {
                    let _ = panel.update(cx, |panel, cx| {
                        panel.session.update(cx, |session, cx| session.heard(&error, cx));
                        panel.end(sentence(&error.to_string()), cx);
                    });
                    return;
                }
            };
            if panel.update(cx, |panel, cx| panel.started(input, cx)).is_err() {
                return;
            }
            while let Some(event) = events.recv().await {
                let heard = panel.update(cx, |panel, cx| match event {
                    ShellEvent::Output(bytes) => panel.show(&bytes, cx),
                    ShellEvent::Ended(code) => {
                        let code = code.filter(|code| *code != 0);
                        let code = code.map(|code| format!(" with code {code}")).unwrap_or_default();
                        panel.end(format!("The shell ended{code}."), cx);
                    }
                });
                if heard.is_err() {
                    return;
                }
            }
        }));
        cx.notify();
    }

    fn started(&mut self, input: UnboundedSender<ShellInput>, cx: &mut Context<Self>) {
        self.state = State::Running(input);
        if let Some(folder) = self.folder.take() {
            self.send(format!(" cd {}\r", quoted(folder.as_str())).into_bytes());
        }
        let (columns, rows) = self.terminal.size();
        if let State::Running(input) = &self.state {
            let _ = input.send(ShellInput::Resize {
                columns: columns as u32,
                rows: rows as u32,
            });
        }
        cx.notify();
    }

    fn end(&mut self, reason: String, cx: &mut Context<Self>) {
        self.state = State::Ended(reason);
        cx.notify();
    }

    fn restart(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.terminal = Terminal::new(self.terminal.size().0, self.terminal.size().1);
        self.title.clear();
        self.focus.focus(window, cx);
        self.open(cx);
    }

    fn show(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        for notice in self.terminal.feed(bytes) {
            match notice {
                Notice::Reply(reply) => self.send(reply),
                Notice::Title(title) => self.title = title,
                Notice::Bell => {}
            }
        }
        cx.notify();
    }

    fn send(&self, bytes: Vec<u8>) {
        if let State::Running(input) = &self.state {
            let _ = input.send(ShellInput::Bytes(bytes));
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let modifiers = keystroke.modifiers;
        if matches!(self.state, State::Ended(_)) && keystroke.key == "enter" {
            cx.stop_propagation();
            self.restart(window, cx);
            return;
        }
        let types_text = keystroke.key_char.is_some() && !modifiers.control && !modifiers.alt && !modifiers.platform;
        let is_named = matches!(keystroke.key.as_str(), "enter" | "tab" | "escape" | "backspace");
        // Plain text arrives through the input method, which also handles accents. Command keys are the app's.
        if modifiers.platform || (types_text && !is_named) {
            return;
        }
        let key = Key {
            name: &keystroke.key,
            text: keystroke.key_char.as_deref(),
            control: modifiers.control,
            alt: modifiers.alt,
            shift: modifiers.shift,
        };
        if let Some(bytes) = self.terminal.key(key) {
            cx.stop_propagation();
            window.prevent_default();
            self.send(bytes);
            cx.notify();
        }
    }

    fn type_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let key = Key {
            name: "",
            text: Some(text),
            ..Key::default()
        };
        if let Some(bytes) = self.terminal.key(key) {
            self.send(bytes);
            cx.notify();
        }
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.terminal.selected_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let bytes = self.terminal.paste(&text);
            self.send(bytes);
            cx.notify();
        }
    }

    fn cell_at(&self, position: Point<Pixels>) -> Cell {
        self.metrics.cell_at(position)
    }

    fn on_press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        let by = match event.click_count {
            1 => SelectBy::Character,
            2 => SelectBy::Word,
            _ => SelectBy::Line,
        };
        self.terminal.start_selection(self.cell_at(event.position), by);
        self.is_selecting = true;
        cx.notify();
    }

    fn on_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.is_selecting && event.pressed_button == Some(MouseButton::Left) {
            self.terminal.extend_selection(self.cell_at(event.position));
            cx.notify();
        }
    }

    fn on_scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let line = self.metrics.line_height;
        self.scrolled += event.delta.pixel_delta(line).y / line.max(px(1.));
        let rows = self.scrolled.trunc();
        self.scrolled -= rows;
        if rows != 0. {
            if let Some(bytes) = self.terminal.scroll(rows as i32) {
                self.send(bytes);
            }
            cx.notify();
        }
    }

    fn menu(&self, this: &Entity<Self>) -> Menu {
        let item = |label: &'static str, mark: Icon, run: fn(&mut Self, &mut Context<Self>)| {
            let this = this.clone();
            MenuItem::new(label)
                .icon(mark)
                .on_select(move |_, _, cx| this.update(cx, run))
        };
        let has_selection = self.terminal.selected_text().is_some();
        Menu::new()
            .item(item("Copy", Icon::Copy, Self::copy).disabled(!has_selection))
            .item(item("Paste", Icon::Edit, Self::paste))
            .item(item("Select all", Icon::Check, |panel, cx| {
                panel.terminal.select_all();
                cx.notify();
            }))
    }
}

/// Quotes a path for a Unix shell.
fn quoted(path: &str) -> String {
    format!("'{}'", path.replace('\'', r"'\''"))
}

impl EntityInputHandler for TerminalPanel {
    fn text_for_range(
        &mut self,
        _: std::ops::Range<usize>,
        _: &mut Option<std::ops::Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: 0..0,
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<std::ops::Range<usize>> {
        (!self.composing.is_empty()).then(|| 0..self.composing.encode_utf16().count())
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.composing.clear();
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<std::ops::Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.composing.clear();
        self.type_text(text, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<std::ops::Range<usize>>,
        text: &str,
        _: Option<std::ops::Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.composing = text.to_owned();
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: std::ops::Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let cursor = self.terminal.frame().cursor?;
        Some(self.metrics.bounds_of(cursor.row, cursor.column, 1))
    }

    fn character_index_for_point(&mut self, _: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        None
    }
}

impl Focusable for TerminalPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for TerminalPanel {
    fn panel_name(&self) -> &'static str {
        "Terminal"
    }
}

impl PanelFace for TerminalPanel {
    fn title(&self, cx: &App) -> SharedString {
        match self.title.is_empty() {
            true => format!("shell — {}", self.session.read(cx).profile().title()).into(),
            false => self.title.clone().into(),
        }
    }

    fn mark(&self, _: &App) -> Option<Icon> {
        Some(Icon::Terminal)
    }

    fn has_close_button(&self, _: &App) -> bool {
        true
    }
}

impl Render for TerminalPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = div()
            .key_context(commands::TERMINAL)
            .flex()
            .flex_col()
            .size_full()
            .bg(cx.colors().surface_0)
            .track_focus(&self.focus);
        if !self.has_shell(cx) {
            return panel.child(
                EmptyState::new(Icon::Terminal, "No terminal over FTP")
                    .text("FTP and FTPS only move files. Connect with SFTP to use a shell on this server."),
            );
        }
        let this = cx.entity();
        let ended = match &self.state {
            State::Ended(reason) => Some(
                line()
                    .flex_none()
                    .gap(px(12.))
                    .px(px(16.))
                    .py(px(8.))
                    .line_above(cx)
                    .child(code(reason.clone()).color(cx.colors().text_3))
                    .child(
                        Button::new("restart-shell", "Start again")
                            .icon(Icon::Refresh)
                            .on_click(cx.listener(|panel, _, window, cx| panel.restart(window, cx))),
                    ),
            ),
            _ => None,
        };
        let opening = matches!(self.state, State::New | State::Opening).then(|| {
            div()
                .absolute()
                .top(PADDING.y)
                .left(PADDING.x)
                .child(code("Starting the shell").color(cx.colors().text_3))
        });
        let menu_for = this.clone();
        panel
            .on_key_down(cx.listener(Self::on_key))
            .on_action(cx.listener(|panel, _: &CopySelection, _, cx| panel.copy(cx)))
            .on_action(cx.listener(|panel, _: &PasteText, _, cx| panel.paste(cx)))
            .child(
                ContextMenu::new("terminal-menu", move |_, cx| menu_for.read(cx).menu(&menu_for))
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .size_full()
                            .cursor_text()
                            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_press))
                            .on_mouse_move(cx.listener(Self::on_move))
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(|panel, _, _, _| panel.is_selecting = false),
                            )
                            .on_scroll(cx.listener(Self::on_scroll))
                            .child(terminal_view(this)),
                    ),
            )
            .children(opening)
            .children(ended)
    }
}

#[cfg(test)]
#[path = "../../../tests/screens/workspace/terminal.rs"]
mod tests;
