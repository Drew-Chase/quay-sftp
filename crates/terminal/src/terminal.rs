use std::sync::{Arc, Mutex, PoisonError};

use alacritty_terminal::Term;
use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::{Config, TermMode, viewport_to_point};
use alacritty_terminal::vte::ansi::Processor;

use crate::{Frame, Key};

const HISTORY: usize = 10_000;
const LONGEST_TITLE: usize = 80;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    /// The program asked something. Send these bytes to it.
    Reply(Vec<u8>),
    /// The program named itself. An empty title means it took the name back.
    Title(String),
    Bell,
}

/// A place on the screen, counted from the top left corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub row: usize,
    pub column: usize,
    /// Whether it is the right half of the character.
    pub right_half: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectBy {
    Character,
    Word,
    Line,
}

#[derive(Clone, Default)]
struct Outbox(Arc<Mutex<Vec<Event>>>);

impl Outbox {
    fn take(&self) -> Vec<Event> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl EventListener for Outbox {
    fn send_event(&self, event: Event) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).push(event);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Size {
    columns: usize,
    rows: usize,
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.rows
    }

    fn screen_lines(&self) -> usize {
        self.rows
    }

    fn columns(&self) -> usize {
        self.columns
    }
}

pub struct Terminal {
    term: Term<Outbox>,
    parser: Processor,
    outbox: Outbox,
    size: Size,
}

impl Terminal {
    pub fn new(columns: usize, rows: usize) -> Self {
        let size = usable(columns, rows);
        let outbox = Outbox::default();
        let config = Config {
            scrolling_history: HISTORY,
            ..Config::default()
        };
        Self {
            term: Term::new(config, &size, outbox.clone()),
            parser: Processor::new(),
            outbox,
            size,
        }
    }

    pub fn feed(&mut self, output: &[u8]) -> Vec<Notice> {
        self.parser.advance(&mut self.term, output);
        let events = self.outbox.take().into_iter();
        events.filter_map(|event| self.notice_of(event)).collect()
    }

    fn notice_of(&self, event: Event) -> Option<Notice> {
        match event {
            Event::PtyWrite(text) => Some(Notice::Reply(text.into_bytes())),
            Event::TextAreaSizeRequest(write) => {
                let size = WindowSize {
                    num_lines: self.size.rows as u16,
                    num_cols: self.size.columns as u16,
                    cell_width: 0,
                    cell_height: 0,
                };
                Some(Notice::Reply(write(size).into_bytes()))
            }
            Event::Title(title) => {
                let visible = title.chars().filter(|character| !character.is_control());
                Some(Notice::Title(visible.take(LONGEST_TITLE).collect()))
            }
            Event::ResetTitle => Some(Notice::Title(String::new())),
            Event::Bell => Some(Notice::Bell),
            _ => None,
        }
    }

    /// Returns whether the size changed, so that the shell has to know.
    pub fn resize(&mut self, columns: usize, rows: usize) -> bool {
        let size = usable(columns, rows);
        let changes = size != self.size;
        if changes {
            self.size = size;
            self.term.resize(size);
        }
        changes
    }

    /// Columns and rows.
    pub fn size(&self) -> (usize, usize) {
        (self.size.columns, self.size.rows)
    }

    pub fn frame(&self) -> Frame {
        Frame::of(&self.term)
    }

    /// The bytes to send for a key, or `None` when the key means nothing to a shell.
    pub fn key(&mut self, key: Key<'_>) -> Option<Vec<u8>> {
        let bytes = key.encode(*self.term.mode())?;
        self.term.selection = None;
        self.term.scroll_display(Scroll::Bottom);
        Some(bytes)
    }

    pub fn paste(&mut self, text: &str) -> Vec<u8> {
        self.term.scroll_display(Scroll::Bottom);
        let text = text.replace("\r\n", "\r").replace('\n', "\r");
        if self.term.mode().contains(TermMode::BRACKETED_PASTE) {
            // Without the escapes, the text can't end the paste early and run commands.
            let text = text.replace('\x1b', "");
            format!("\x1b[200~{text}\x1b[201~").into_bytes()
        } else {
            text.into_bytes()
        }
    }

    /// Scrolls towards older lines when `rows` is above zero. Returns the bytes to send instead
    /// while a full-screen program is running, since it has no older lines.
    pub fn scroll(&mut self, rows: i32) -> Option<Vec<u8>> {
        if !self.term.mode().contains(TermMode::ALT_SCREEN) {
            self.term.scroll_display(Scroll::Delta(rows));
            return None;
        }
        let name = if rows > 0 { "up" } else { "down" };
        let key = Key { name, ..Key::default() };
        let bytes = key.encode(*self.term.mode())?;
        Some(bytes.repeat(rows.unsigned_abs() as usize))
    }

    pub fn start_selection(&mut self, cell: Cell, by: SelectBy) {
        let kind = match by {
            SelectBy::Character => SelectionType::Simple,
            SelectBy::Word => SelectionType::Semantic,
            SelectBy::Line => SelectionType::Lines,
        };
        let (point, side) = self.place(cell);
        self.term.selection = Some(Selection::new(kind, point, side));
    }

    pub fn extend_selection(&mut self, cell: Cell) {
        let (point, side) = self.place(cell);
        if let Some(selection) = &mut self.term.selection {
            selection.update(point, side);
        }
    }

    pub fn select_all(&mut self) {
        let start = Point::new(self.term.topmost_line(), Column(0));
        let end = Point::new(self.term.bottommost_line(), self.term.last_column());
        let mut selection = Selection::new(SelectionType::Simple, start, Side::Left);
        selection.update(end, Side::Right);
        self.term.selection = Some(selection);
    }

    pub fn clear_selection(&mut self) {
        self.term.selection = None;
    }

    pub fn selected_text(&self) -> Option<String> {
        self.term.selection_to_string().filter(|text| !text.is_empty())
    }

    fn place(&self, cell: Cell) -> (Point, Side) {
        let row = cell.row.min(self.size.rows - 1);
        let column = Column(cell.column.min(self.size.columns - 1));
        let point = viewport_to_point(self.term.grid().display_offset(), Point::new(row, column));
        let side = if cell.right_half { Side::Right } else { Side::Left };
        (point, side)
    }
}

fn usable(columns: usize, rows: usize) -> Size {
    Size {
        columns: columns.clamp(2, 1000),
        rows: rows.clamp(1, 500),
    }
}

#[cfg(test)]
#[path = "../tests/terminal.rs"]
mod tests;
