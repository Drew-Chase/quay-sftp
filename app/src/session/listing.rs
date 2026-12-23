use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use quay_core::Entry;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Column {
    #[default]
    Name,
    Size,
    Modified,
    Permissions,
    Owner,
}

impl Column {
    pub const ALL: [Self; 5] = [Self::Name, Self::Size, Self::Modified, Self::Permissions, Self::Owner];

    pub fn title(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Size => "Size",
            Self::Modified => "Modified",
            Self::Permissions => "Perm",
            Self::Owner => "Owner",
        }
    }
}

/// One line on the screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// The path below the listed folder, such as `src/main.rs`.
    pub key: String,
    pub depth: usize,
    pub is_expanded: bool,
    pub entry: Entry,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pick {
    /// Adds or removes one row, as with Ctrl.
    pub toggles: bool,
    /// Selects everything up to the row, as with Shift.
    pub extends: bool,
}

/// The rows of a folder, and which of them are selected. It never talks to a server.
#[derive(Default)]
pub struct Listing {
    entries: Vec<Entry>,
    /// The entries of the folders that are open in the tree, by key.
    expanded: BTreeMap<String, Vec<Entry>>,
    rows: Rc<Vec<Row>>,
    selected: Rc<BTreeSet<String>>,
    cursor: Option<String>,
    anchor: Option<String>,
    column: Column,
    is_descending: bool,
    filter: String,
    shows_hidden: bool,
}

impl Row {
    /// The key of the folder the row is in. Empty for the listed folder itself.
    pub fn parent(&self) -> &str {
        self.key.rsplit_once('/').map_or("", |(parent, _)| parent)
    }
}

impl Listing {
    pub fn new(shows_hidden: bool) -> Self {
        Self {
            shows_hidden,
            ..Self::default()
        }
    }

    pub fn rows(&self) -> &Rc<Vec<Row>> {
        &self.rows
    }

    pub fn total(&self) -> usize {
        self.entries.len()
    }

    pub fn column(&self) -> Column {
        self.column
    }

    pub fn is_descending(&self) -> bool {
        self.is_descending
    }

    pub fn selected_keys(&self) -> &Rc<BTreeSet<String>> {
        &self.selected
    }

    pub fn selected(&self) -> Vec<Row> {
        let is_selected = |row: &&Row| self.selected.contains(&row.key);
        self.rows.iter().filter(is_selected).cloned().collect()
    }

    /// The selection without what is inside a selected folder.
    pub fn selected_top(&self) -> Vec<Row> {
        let is_inside = |row: &Row| {
            let mut ends = row.key.match_indices('/').map(|(end, _)| &row.key[..end]);
            ends.any(|parent| self.selected.contains(parent))
        };
        self.selected().into_iter().filter(|row| !is_inside(row)).collect()
    }

    pub fn cursor(&self) -> Option<usize> {
        self.position(self.cursor.as_deref()?)
    }

    pub fn cursor_row(&self) -> Option<&Row> {
        self.rows.get(self.cursor()?)
    }

    fn position(&self, key: &str) -> Option<usize> {
        self.rows.iter().position(|row| row.key == key)
    }

    /// Shows another folder.
    pub fn open(&mut self, entries: Vec<Entry>) {
        self.expanded.clear();
        self.selected = Rc::default();
        self.cursor = None;
        self.anchor = None;
        self.entries = entries;
        self.rebuild();
    }

    /// Shows the same folder again and keeps what is still there selected.
    pub fn refresh(&mut self, entries: Vec<Entry>) {
        self.entries = entries;
        self.rebuild();
    }

    pub fn expand(&mut self, key: &str, entries: Vec<Entry>) {
        self.expanded.insert(key.to_owned(), entries);
        self.rebuild();
    }

    pub fn collapse(&mut self, key: &str) {
        let below = format!("{key}/");
        self.expanded
            .retain(|other, _| other != key && !other.starts_with(&below));
        self.rebuild();
    }

    pub fn collapse_all(&mut self) {
        if !self.expanded.is_empty() {
            self.expanded.clear();
            self.rebuild();
        }
    }

    pub fn expanded_keys(&self) -> Vec<String> {
        self.expanded.keys().cloned().collect()
    }

    pub fn sort_by(&mut self, column: Column) {
        self.is_descending = self.column == column && !self.is_descending;
        self.column = column;
        self.rebuild();
    }

    pub fn set_filter(&mut self, filter: &str) {
        let filter = filter.trim().to_lowercase();
        if self.filter != filter {
            self.filter = filter;
            self.rebuild();
        }
    }

    pub fn show_hidden(&mut self, shows_hidden: bool) {
        if self.shows_hidden != shows_hidden {
            self.shows_hidden = shows_hidden;
            self.rebuild();
        }
    }

    fn rebuild(&mut self) {
        let mut rows = Vec::with_capacity(self.entries.len());
        self.add_rows(&self.entries, "", 0, &mut rows);
        let kept = rows.iter().filter(|row| self.selected.contains(&row.key));
        self.selected = Rc::new(kept.map(|row| row.key.clone()).collect());
        let is_there = |key: &String| rows.iter().any(|row| row.key == *key);
        self.cursor = self.cursor.take().filter(is_there);
        self.anchor = self.anchor.take().filter(is_there);
        self.rows = Rc::new(rows);
    }

    fn add_rows(&self, entries: &[Entry], parent: &str, depth: usize, rows: &mut Vec<Row>) {
        let mut shown: Vec<_> = entries.iter().filter(|entry| self.shows(entry)).collect();
        shown.sort_by(|left, right| self.compare(left, right));
        for entry in shown {
            let key = format!("{parent}{}", entry.name);
            let children = self.expanded.get(&key);
            rows.push(Row {
                key: key.clone(),
                depth,
                is_expanded: children.is_some(),
                entry: entry.clone(),
            });
            if let Some(children) = children {
                self.add_rows(children, &format!("{key}/"), depth + 1, rows);
            }
        }
    }

    fn shows(&self, entry: &Entry) -> bool {
        let is_hidden = entry.name.starts_with('.');
        (self.shows_hidden || !is_hidden)
            && (self.filter.is_empty() || entry.name.to_lowercase().contains(&self.filter))
    }

    fn compare(&self, left: &Entry, right: &Entry) -> Ordering {
        let by_kind = right.is_folder().cmp(&left.is_folder());
        let by_name = || compare_names(&left.name, &right.name);
        let by_column = match self.column {
            Column::Name => by_name(),
            Column::Size => left.size.cmp(&right.size),
            Column::Modified => left.modified.cmp(&right.modified),
            Column::Permissions => mode(left).cmp(&mode(right)),
            Column::Owner => left.owner.cmp(&right.owner),
        };
        let by_column = if self.is_descending {
            by_column.reverse()
        } else {
            by_column
        };
        by_kind.then(by_column).then_with(by_name)
    }

    pub fn pick(&mut self, index: usize, pick: Pick) {
        let Some(key) = self.rows.get(index).map(|row| row.key.clone()) else {
            return;
        };
        let mut selected = if pick.toggles {
            (*self.selected).clone()
        } else {
            BTreeSet::new()
        };
        if pick.extends {
            let anchor = self.anchor.as_deref().and_then(|anchor| self.position(anchor));
            let anchor = anchor.unwrap_or(index);
            let range = anchor.min(index)..=anchor.max(index);
            selected.extend(self.rows[range].iter().map(|row| row.key.clone()));
        } else {
            if !(pick.toggles && selected.remove(&key)) {
                selected.insert(key.clone());
            }
            self.anchor = Some(key.clone());
        }
        self.selected = Rc::new(selected);
        self.cursor = Some(key);
    }

    /// Selects the row unless it is part of the selection already, as a right click does.
    pub fn pick_for_menu(&mut self, index: usize) {
        let is_selected = self.rows.get(index).is_some_and(|row| self.selected.contains(&row.key));
        if !is_selected {
            self.pick(index, Pick::default());
        }
    }

    pub fn move_cursor(&mut self, step: isize, extends: bool) {
        let Some(last) = self.rows.len().checked_sub(1) else {
            return;
        };
        let next = match self.cursor() {
            Some(index) => index.saturating_add_signed(step).min(last),
            None if step < 0 => last,
            None => 0,
        };
        self.pick(
            next,
            Pick {
                extends,
                toggles: false,
            },
        );
    }

    /// Moves on without changing the selection.
    pub fn step_cursor(&mut self, step: isize) {
        let Some(last) = self.rows.len().checked_sub(1) else {
            return;
        };
        let next = self
            .cursor()
            .map_or(0, |index| index.saturating_add_signed(step).min(last));
        self.cursor = Some(self.rows[next].key.clone());
    }

    /// Picks the next name with this beginning. A longer beginning may still match the row it is on.
    pub fn pick_beginning(&mut self, beginning: &str) {
        let count = self.rows.len();
        let is_longer = beginning.chars().nth(1).is_some();
        let start = self
            .cursor()
            .map_or(0, |index| if is_longer { index } else { index + 1 });
        let beginning = beginning.to_lowercase();
        let mut following = (start..start + count).map(|index| index % count);
        let found = following.find(|index| self.rows[*index].entry.name.to_lowercase().starts_with(&beginning));
        if let Some(index) = found {
            self.pick(index, Pick::default());
        }
    }

    pub fn select_all(&mut self) {
        self.selected = Rc::new(self.rows.iter().map(|row| row.key.clone()).collect());
    }

    pub fn clear_selection(&mut self) {
        self.selected = Rc::default();
    }

    pub fn select_name(&mut self, name: &str) {
        if let Some(index) = self.position(name) {
            self.pick(index, Pick::default());
        }
    }
}

fn mode(entry: &Entry) -> Option<u32> {
    entry.permissions.map(|permissions| permissions.mode())
}

/// Ignores case and compares numbers by value, so that `file2` comes before `file10`.
fn compare_names(left: &str, right: &str) -> Ordering {
    let (mut one, mut other) = (left.chars().peekable(), right.chars().peekable());
    loop {
        match (one.peek().copied(), other.peek().copied()) {
            (None, None) => return left.cmp(right),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(a), Some(b)) if a.is_ascii_digit() && b.is_ascii_digit() => {
                let (first, second) = (take_number(&mut one), take_number(&mut other));
                let order = first.len().cmp(&second.len()).then_with(|| first.cmp(&second));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(a), Some(b)) => {
                let order = a.to_lowercase().cmp(b.to_lowercase());
                if order != Ordering::Equal {
                    return order;
                }
                one.next();
                other.next();
            }
        }
    }
}

fn take_number(characters: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    let mut digits = String::new();
    while let Some(digit) = characters.next_if(char::is_ascii_digit) {
        if digit != '0' || !digits.is_empty() {
            digits.push(digit);
        }
    }
    digits
}

#[cfg(test)]
#[path = "../../tests/session/listing.rs"]
mod tests;
