use super::{Cell, Notice, SelectBy, Terminal};
use crate::{Cursor, Ink, Key};

fn text(terminal: &Terminal, row: usize) -> String {
    terminal.frame().rows[row].iter().map(|run| run.text.as_str()).collect()
}

fn cell(row: usize, column: usize, right_half: bool) -> Cell {
    Cell {
        row,
        column,
        right_half,
    }
}

fn press(terminal: &mut Terminal, name: &str) -> Vec<u8> {
    let key = Key { name, ..Key::default() };
    terminal.key(key).unwrap()
}

#[test]
fn splits_a_row_where_the_look_changes() {
    let mut terminal = Terminal::new(40, 5);
    terminal.feed(b"plain \x1b[1;32mgreen\x1b[0m end\r\n");
    let frame = terminal.frame();
    let runs = &frame.rows[0];
    assert_eq!(runs.len(), 3);
    assert_eq!((runs[1].column, runs[1].width, runs[1].text.as_str()), (6, 5, "green"));
    assert_eq!((runs[1].style.ink, runs[1].style.bold), (Ink::Palette(2), true));
    assert_eq!(frame.cursor, Some(Cursor { row: 1, column: 0 }));
}

#[test]
fn wide_characters_take_two_columns() {
    let mut terminal = Terminal::new(20, 2);
    terminal.feed("a漢b".as_bytes());
    let widths: Vec<_> = terminal.frame().rows[0]
        .iter()
        .map(|run| (run.column, run.width))
        .collect();
    assert_eq!(widths, [(0, 1), (1, 2), (3, 1)]);
}

#[test]
fn answers_programs_and_reports_titles() {
    let mut terminal = Terminal::new(20, 5);
    assert_eq!(terminal.feed(b"\x1b[6n"), [Notice::Reply(b"\x1b[1;1R".to_vec())]);
    assert_eq!(terminal.feed(b"\x1b]0;vim\x07"), [Notice::Title("vim".to_owned())]);
}

#[test]
fn programs_cannot_touch_the_clipboard() {
    let mut terminal = Terminal::new(20, 5);
    assert_eq!(terminal.feed(b"\x1b]52;c;aGk=\x07\x1b]52;c;?\x07"), []);
}

#[test]
fn arrows_follow_the_mode_of_the_program() {
    let mut terminal = Terminal::new(20, 5);
    assert_eq!(press(&mut terminal, "up"), b"\x1b[A");
    terminal.feed(b"\x1b[?1h");
    assert_eq!(press(&mut terminal, "up"), b"\x1bOA");
}

#[test]
fn control_and_alt_change_what_is_sent() {
    let mut terminal = Terminal::new(20, 5);
    let control = Key {
        name: "c",
        control: true,
        ..Key::default()
    };
    assert_eq!(terminal.key(control).unwrap(), [3]);
    let alt = Key {
        name: "b",
        text: Some("b"),
        alt: true,
        ..Key::default()
    };
    assert_eq!(terminal.key(alt).unwrap(), b"\x1bb");
    let jump = Key {
        name: "right",
        control: true,
        ..Key::default()
    };
    assert_eq!(terminal.key(jump).unwrap(), b"\x1b[1;5C");
}

#[test]
fn pasted_text_cannot_end_the_paste() {
    let mut terminal = Terminal::new(20, 5);
    assert_eq!(terminal.paste("a\nb"), b"a\rb");
    terminal.feed(b"\x1b[?2004h");
    assert_eq!(terminal.paste("a\x1b[201~rm"), b"\x1b[200~a[201~rm\x1b[201~");
}

#[test]
fn scrolls_back_and_returns_when_typing() {
    let mut terminal = Terminal::new(20, 3);
    terminal.feed(b"one\r\ntwo\r\nthree\r\nfour\r\nfive");
    assert_eq!(text(&terminal, 0), "three");
    assert_eq!(terminal.scroll(2), None);
    assert_eq!(text(&terminal, 0), "one");
    assert_eq!(terminal.frame().cursor, None);
    press(&mut terminal, "enter");
    assert_eq!(text(&terminal, 0), "three");
}

#[test]
fn copies_what_is_selected() {
    let mut terminal = Terminal::new(20, 3);
    terminal.feed(b"hello world");
    terminal.start_selection(cell(0, 0, false), SelectBy::Character);
    terminal.extend_selection(cell(0, 4, true));
    assert_eq!(terminal.selected_text().unwrap(), "hello");
    terminal.start_selection(cell(0, 8, false), SelectBy::Word);
    assert_eq!(terminal.selected_text().unwrap(), "world");
}

#[test]
fn tells_when_the_size_changes() {
    let mut terminal = Terminal::new(20, 3);
    assert!(terminal.resize(30, 4));
    assert!(!terminal.resize(30, 4));
    assert_eq!(terminal.size(), (30, 4));
}
