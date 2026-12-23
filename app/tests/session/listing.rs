use quay_core::EntryKind;

use super::*;

fn file(name: &str, size: u64) -> Entry {
    Entry {
        size: Some(size),
        ..Entry::new(name, EntryKind::File)
    }
}

fn sample() -> Listing {
    let mut listing = Listing::new(false);
    listing.open(vec![
        file("b10.txt", 1),
        file("B2.txt", 3),
        file("a.txt", 2),
        file(".env", 9),
        Entry::new("src", EntryKind::Folder),
    ]);
    listing
}

fn keys(listing: &Listing) -> Vec<&str> {
    listing.rows().iter().map(|row| row.key.as_str()).collect()
}

fn selected(listing: &Listing) -> Vec<&str> {
    listing.selected_keys().iter().map(String::as_str).collect()
}

const SHIFT: Pick = Pick {
    extends: true,
    toggles: false,
};
const CONTROL: Pick = Pick {
    extends: false,
    toggles: true,
};

#[test]
fn folders_come_first_and_numbers_count() {
    assert_eq!(keys(&sample()), ["src", "a.txt", "B2.txt", "b10.txt"]);
}

#[test]
fn sorting_twice_turns_the_order_around() {
    let mut listing = sample();
    listing.sort_by(Column::Size);
    assert_eq!(keys(&listing), ["src", "b10.txt", "a.txt", "B2.txt"]);
    listing.sort_by(Column::Size);
    assert_eq!(keys(&listing), ["src", "B2.txt", "a.txt", "b10.txt"]);
}

#[test]
fn hidden_files_and_the_filter_change_what_shows() {
    let mut listing = sample();
    listing.show_hidden(true);
    listing.set_filter(" EN ");
    assert_eq!(keys(&listing), [".env"]);
}

#[test]
fn shift_and_control_extend_the_selection() {
    let mut listing = sample();
    listing.pick(1, Pick::default());
    listing.pick(3, SHIFT);
    assert_eq!(selected(&listing), ["B2.txt", "a.txt", "b10.txt"]);
    listing.pick(2, CONTROL);
    assert_eq!(selected(&listing), ["a.txt", "b10.txt"]);
}

#[test]
fn a_hidden_row_is_never_selected() {
    let mut listing = sample();
    listing.select_all();
    listing.set_filter("a.txt");
    assert_eq!(selected(&listing), ["a.txt"]);
}

#[test]
fn refreshing_keeps_the_selection_and_opening_drops_it() {
    let mut listing = sample();
    listing.pick(1, Pick::default());
    listing.refresh(vec![file("a.txt", 5), file("new", 1)]);
    assert_eq!((selected(&listing), listing.cursor()), (vec!["a.txt"], Some(0)));
    listing.open(vec![file("a.txt", 5)]);
    assert!(listing.selected_keys().is_empty());
}

#[test]
fn a_right_click_keeps_a_larger_selection() {
    let mut listing = sample();
    listing.select_all();
    listing.pick_for_menu(1);
    assert_eq!(listing.selected().len(), 4);
    listing.clear_selection();
    listing.pick_for_menu(1);
    assert_eq!(selected(&listing), ["a.txt"]);
}

#[test]
fn open_folders_show_their_entries_below() {
    let mut listing = sample();
    listing.expand("src", vec![file("main.rs", 1), Entry::new("deep", EntryKind::Folder)]);
    listing.expand("src/deep", vec![file("x", 1)]);
    assert_eq!(keys(&listing)[..4], ["src", "src/deep", "src/deep/x", "src/main.rs"]);
    assert_eq!(listing.rows()[2].depth, 2);
    listing.collapse("src");
    assert_eq!(keys(&listing).len(), 4);
}

#[test]
fn the_cursor_stays_inside() {
    let mut listing = sample();
    listing.move_cursor(-1, false);
    assert_eq!(listing.cursor(), Some(3));
    listing.move_cursor(5, false);
    assert_eq!(listing.cursor(), Some(3));
    listing.move_cursor(-50, true);
    assert_eq!(listing.selected().len(), 4);
}

#[test]
fn what_is_inside_a_selected_folder_is_not_selected_twice() {
    let mut listing = sample();
    listing.expand("src", vec![file("main.rs", 1)]);
    listing.select_all();
    let top = listing.selected_top();
    assert_eq!(top.len(), 4);
    assert!(top.iter().all(|row| row.parent().is_empty()));
}

#[test]
fn typing_finds_a_name() {
    let mut listing = sample();
    listing.pick_beginning("b");
    assert_eq!(selected(&listing), ["B2.txt"]);
    listing.pick_beginning("b1");
    assert_eq!(selected(&listing), ["b10.txt"]);
    listing.pick_beginning("b");
    assert_eq!(selected(&listing), ["B2.txt"], "the search goes around");
    listing.pick_beginning("nothing");
    assert_eq!(selected(&listing), ["B2.txt"]);
}

#[test]
fn the_cursor_moves_without_the_selection() {
    let mut listing = sample();
    listing.move_cursor(1, false);
    listing.step_cursor(2);
    assert_eq!(listing.cursor(), Some(2));
    assert_eq!(selected(&listing), ["src"]);
}
