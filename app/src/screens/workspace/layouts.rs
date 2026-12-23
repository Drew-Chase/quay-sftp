use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::arrangement::{Arrangement, Side, Slot};

const VERSION: u32 = 1;
const DEEPEST_SPLIT: usize = 8;

const FILES: Slot = Slot::Files(0);
const TERMINAL: Slot = Slot::Terminal(0);

/// The layouts of the design, to choose from in the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    FilesOnly,
    TerminalBelow,
    TallTerminalBelow,
    EditorBelow,
    TerminalAndEditorBelow,
    TerminalRight,
    EditorRight,
    EditorOverTerminal,
}

impl Preset {
    pub const ALL: [Self; 8] = [
        Self::FilesOnly,
        Self::TerminalBelow,
        Self::TallTerminalBelow,
        Self::EditorBelow,
        Self::TerminalAndEditorBelow,
        Self::TerminalRight,
        Self::EditorRight,
        Self::EditorOverTerminal,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::FilesOnly => "Files only",
            Self::TerminalBelow => "Terminal below",
            Self::TallTerminalBelow => "Tall terminal below",
            Self::EditorBelow => "Editor below",
            Self::TerminalAndEditorBelow => "Terminal and editor below",
            Self::TerminalRight => "Terminal on the right",
            Self::EditorRight => "Editor on the right",
            Self::EditorOverTerminal => "Editor over terminal",
        }
    }

    pub fn arrangement(self) -> Arrangement {
        let one = |slot| Arrangement::tabs([slot]);
        let below = |files, panel, size| Arrangement::column([(files, one(FILES)), (size, one(panel))]);
        let right = |panel| Arrangement::row([(620., one(FILES)), (580., panel)]);
        let work = match self {
            Self::FilesOnly => one(FILES),
            Self::TerminalBelow => below(550., TERMINAL, 230.),
            Self::TallTerminalBelow => below(320., TERMINAL, 460.),
            Self::EditorBelow => below(340., Slot::Editor, 440.),
            Self::TerminalAndEditorBelow => {
                let both = Arrangement::row([(600., one(TERMINAL)), (600., one(Slot::Editor))]);
                Arrangement::column([(380., one(FILES)), (400., both)])
            }
            Self::TerminalRight => right(one(TERMINAL)),
            Self::EditorRight => right(one(Slot::Editor)),
            Self::EditorOverTerminal => right(Arrangement::column([(480., one(Slot::Editor)), (300., one(TERMINAL))])),
        };
        work.with_edge(Side::Left, 240. / 1440., Slot::Places)
    }
}

#[derive(Serialize, Deserialize)]
struct SavedLayout {
    version: u32,
    layout: Arrangement,
    /// Missing in files from before hidden panels were saved.
    #[serde(default)]
    hidden: Vec<HiddenPanel>,
}

/// A panel that is not shown, with the layout from just before it was hidden.
#[derive(Serialize, Deserialize)]
struct HiddenPanel {
    slot: Slot,
    before: Arrangement,
}

/// The layouts from just before panels were hidden.
pub type BeforeHiding = HashMap<Slot, Arrangement>;

/// The panels a new connection starts with: at most one of each kind, because the tabs belong to one server.
pub fn tidy(layout: Arrangement) -> Option<Arrangement> {
    let mut kept: Vec<Slot> = Vec::new();
    // Tabs in front go first, so that they are the ones that stay.
    for slot in layout.shown().chain(layout.slots()) {
        if !kept.iter().any(|other| kind_of(*other) == kind_of(slot)) {
            kept.push(slot);
        }
    }
    layout.keep(&|slot| kept.contains(&slot)).map(renumbered)
}

fn renumbered(layout: Arrangement) -> Arrangement {
    let slots: Vec<_> = layout.slots().collect();
    let changed = slots.into_iter().filter(|slot| kind_of(*slot) != *slot);
    changed.fold(layout, |layout, slot| layout.replace(slot, &[kind_of(slot)], 0))
}

fn kind_of(slot: Slot) -> Slot {
    match slot {
        Slot::Files(_) => FILES,
        Slot::Terminal(_) => TERMINAL,
        Slot::Document(_) => Slot::Editor,
        slot => slot,
    }
}

pub fn write_layout(layout: Arrangement, before_hiding: &BeforeHiding) -> Option<Value> {
    let layout = tidy(layout)?;
    let mut hidden: Vec<_> = before_hiding
        .iter()
        .filter_map(|(slot, before)| {
            Some(HiddenPanel {
                slot: kind_of(*slot),
                before: tidy(before.clone())?,
            })
        })
        .filter(|hidden| is_usable(hidden, &layout))
        .collect();
    // The same layout has to give the same file.
    hidden.sort_by_key(|hidden| format!("{:?}", hidden.slot));
    hidden.dedup_by_key(|hidden| hidden.slot);
    let saved = SavedLayout {
        version: VERSION,
        layout,
        hidden,
    };
    serde_json::to_value(saved).ok()
}

pub fn read_layout(saved: Value) -> Option<(Arrangement, BeforeHiding)> {
    if saved.get("version")?.as_u64()? != u64::from(VERSION) {
        return None;
    }
    let SavedLayout { layout, hidden, .. } = serde_json::from_value(saved).ok()?;
    if !is_sound(&layout) {
        return None;
    }
    let layout = tidy(layout).filter(|layout| layout.contains(FILES))?;
    let hidden = hidden.into_iter().filter(|hidden| is_usable(hidden, &layout));
    let before_hiding = hidden.map(|hidden| (hidden.slot, hidden.before)).collect();
    Some((layout, before_hiding))
}

fn is_usable(hidden: &HiddenPanel, layout: &Arrangement) -> bool {
    let HiddenPanel { slot, before } = hidden;
    is_sound(before) && before.contains(*slot) && !layout.contains(*slot)
}

fn is_sound(layout: &Arrangement) -> bool {
    is_well_formed(layout, 0) && !has_repeated_slot(layout)
}

fn has_repeated_slot(layout: &Arrangement) -> bool {
    let slots: Vec<_> = layout.slots().collect();
    let mut positions = slots.iter().enumerate();
    positions.any(|(index, slot)| slots[..index].contains(slot))
}

fn is_well_formed(layout: &Arrangement, depth: usize) -> bool {
    match layout {
        Arrangement::Tabs { slots, active } => *active < slots.len(),
        Arrangement::Split { parts, .. } => {
            let is_sound = |size: f32| size.is_finite() && size > 0.;
            depth < DEEPEST_SPLIT
                && !parts.is_empty()
                && parts
                    .iter()
                    .all(|part| is_sound(part.size) && is_well_formed(&part.content, depth + 1))
        }
    }
}

/// Fills a preset with the panels that are open. Open files are never left out, because they may have changes.
pub fn filled(preset: Arrangement, files: &[Slot], terminals: &[Slot], documents: &[Slot]) -> Arrangement {
    let mut layout = preset;
    if !files.is_empty() {
        layout = layout.replace(FILES, files, 0);
    }
    if !terminals.is_empty() {
        layout = layout.replace(TERMINAL, terminals, 0);
    }
    if documents.is_empty() {
        return layout;
    }
    if layout.contains(Slot::Editor) {
        return layout.replace(Slot::Editor, documents, 0);
    }
    let first = files.first().copied().unwrap_or(FILES);
    documents
        .iter()
        .fold(layout, |layout, document| layout.with_split_or_tab(first, *document))
}

impl Arrangement {
    /// Opens a file beside files that are open already, or right of the folder.
    pub fn with_split_or_tab(self, files: Slot, document: Slot) -> Self {
        let mut slots: Vec<_> = self.slots().collect();
        slots.reverse();
        if let Some(open) = slots.into_iter().find(|slot| matches!(slot, Slot::Document(_))) {
            return self.with_tab_after(open, document);
        }
        if self.contains(Slot::Editor) {
            return self.replace(Slot::Editor, &[document], 0);
        }
        self.with_split_beside(files, Side::Right, 0.5, document)
    }
}

/// Shows a panel again: where it was when it was hidden, or else in its usual place.
pub fn with_panel(current: Arrangement, slot: Slot, remembered: Option<&Arrangement>, files: Slot) -> Arrangement {
    if let Some(restored) = remembered.and_then(|remembered| put_back(&current, slot, remembered)) {
        return restored;
    }
    match slot {
        Slot::Places => current.with_edge(Side::Left, 240. / 1440., slot),
        Slot::Transfers => current.with_edge(Side::Bottom, 0.25, slot),
        Slot::Local => current.with_split_beside(files, Side::Left, 0.45, slot),
        Slot::Terminal(_) => current.with_split_beside(files, Side::Bottom, 0.35, slot),
        Slot::Editor | Slot::Document(_) | Slot::Files(_) => current.with_split_beside(files, Side::Right, 0.5, slot),
    }
}

fn put_back(current: &Arrangement, slot: Slot, remembered: &Arrangement) -> Option<Arrangement> {
    let is_present = |other: Slot| other == slot || current.contains(other);
    let candidate = remembered.clone().keep(&is_present)?;
    let rest = candidate.clone().without(slot)?;
    (candidate.contains(slot) && rest.has_same_shape(current)).then_some(candidate)
}

#[cfg(test)]
#[path = "../../../tests/screens/workspace/layouts.rs"]
mod tests;
