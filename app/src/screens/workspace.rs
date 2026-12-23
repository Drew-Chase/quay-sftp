mod actions;
mod address_bar;
mod arrangement;
mod bars;
mod dock;
mod document;
mod file_list;
mod files;
mod layouts;
mod local;
mod places;
mod terminal;
mod transfers;

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::{
    App, AppContext, Context, Entity, EventEmitter, Focusable, IntoElement, ParentElement, Render, Styled,
    Subscription, Task, Window,
    base::dock::{DockArea, PanelId, PanelView},
    div, px,
};
use quay_core::RemotePath;
use quay_ui::{
    dock::{DockStage, PanelFace, register_face},
    layout::Notice,
    prelude::*,
    toast::{self, Toast},
};
use serde_json::Value;

use crate::overlay;
use crate::screens::dialogs::ConflictDialog;
use crate::session::{Session, SessionEvent};
use crate::state::AppState;
use address_bar::{AddressBar, AddressEvent};
use arrangement::{Arrangement, Slot};
use document::{DocumentEvent, DocumentPanel, EditorPlace};
use files::{FilesEvent, FilesPanel};
use layouts::Preset;
use local::{LocalPanel, Upload};
use places::{PlacesEvent, PlacesPanel, save_bookmarks};
use terminal::TerminalPanel;
use transfers::TransfersPanel;

pub use actions::with_commands;

pub fn register_panels(cx: &mut App) {
    register_face::<FilesPanel>(cx);
    register_face::<LocalPanel>(cx);
    register_face::<PlacesPanel>(cx);
    register_face::<TransfersPanel>(cx);
    register_face::<TerminalPanel>(cx);
    register_face::<DocumentPanel>(cx);
    register_face::<EditorPlace>(cx);
}

pub enum WorkspaceEvent {
    Reconnect,
}

enum Content {
    Files(Entity<FilesPanel>),
    Local(Entity<LocalPanel>),
    Places(Entity<PlacesPanel>),
    Document(Entity<DocumentPanel>),
    Other,
}

struct OpenPanel {
    view: Arc<dyn PanelView>,
    id: PanelId,
    content: Content,
    _events: Vec<Subscription>,
}

/// Everything about one server: its files, terminals and open documents in panels that can be docked anywhere.
pub struct Workspace {
    state: AppState,
    session: Entity<Session>,
    address: Entity<AddressBar>,
    area: Entity<DockArea>,
    stage: Entity<DockStage>,
    panels: HashMap<Slot, OpenPanel>,
    arrangement: Arrangement,
    /// The arrangement from just before a panel was hidden, to put it back where it was.
    before_hiding: HashMap<Slot, Arrangement>,
    active_files: Slot,
    focused: Option<Slot>,
    next_number: u32,
    /// Set while panels are placed, when changes of the dock are our own.
    is_placing: bool,
    is_loaded: bool,
    saving: Option<Task<()>>,
    saved: Option<Value>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<WorkspaceEvent> for Workspace {}

impl Workspace {
    pub fn new(state: AppState, session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let home = session.read(cx).home().clone();
        let address = cx.new(|cx| AddressBar::new(home, window, cx));
        let area = Self::new_area(window, cx);
        let subscriptions = vec![
            cx.subscribe_in(&session, window, Self::on_session_event),
            cx.observe(&session, |_, _, cx| cx.notify()),
            cx.subscribe_in(&address, window, |workspace, _, event, window, cx| {
                if let AddressEvent::Go(path) = event {
                    workspace.with_files(cx, |files, cx| files.go(path.clone(), cx));
                }
                workspace.focus(workspace.active_files, window, cx);
            }),
            cx.subscribe_in(&area, window, Self::on_dock_event),
            cx.on_app_quit(|workspace, cx| workspace.save_before_quitting(cx)),
        ];
        let mut workspace = Self {
            stage: cx.new(|cx| DockStage::new(area.clone(), cx)),
            area,
            address,
            state,
            session,
            panels: HashMap::new(),
            arrangement: Preset::FilesOnly.arrangement(),
            before_hiding: HashMap::new(),
            active_files: Slot::Files(0),
            focused: None,
            next_number: 1,
            is_placing: false,
            is_loaded: false,
            saving: None,
            saved: None,
            _subscriptions: subscriptions,
        };
        workspace.load_layout(window, cx);
        workspace
    }

    pub fn session(&self) -> &Entity<Session> {
        &self.session
    }

    fn new_slot(&mut self, kind: fn(u32) -> Slot) -> Slot {
        let slot = kind(self.next_number);
        self.next_number += 1;
        slot
    }

    /// The panel in a place, made when it is needed for the first time.
    fn panel(&mut self, slot: Slot, window: &mut Window, cx: &mut Context<Self>) -> Arc<dyn PanelView> {
        if let Some(panel) = self.panels.get(&slot) {
            return panel.view.clone();
        }
        match slot {
            Slot::Files(_) => {
                let home = self.session.read(cx).home().clone();
                self.add_files(slot, home, window, cx);
            }
            Slot::Terminal(_) => self.add_terminal(slot, None, window, cx),
            Slot::Local => {
                let local = cx.new(|cx| LocalPanel::new(&self.state, self.session.clone(), window, cx));
                let events = cx.subscribe(&local, |workspace, _, Upload(paths), cx| {
                    workspace.with_files(cx, |files, cx| files.upload(paths, None, cx));
                });
                self.add(slot, local.clone(), Content::Local(local), vec![events], window, cx);
            }
            Slot::Places => {
                let places = cx.new(|cx| PlacesPanel::new(self.state.clone(), self.session.clone(), cx));
                let events = cx.subscribe_in(&places, window, Self::on_places_event);
                self.add(slot, places.clone(), Content::Places(places), vec![events], window, cx);
            }
            Slot::Transfers => {
                let transfers = cx.new(|cx| TransfersPanel::new(self.session.clone(), cx));
                self.add(slot, transfers, Content::Other, Vec::new(), window, cx);
            }
            Slot::Editor | Slot::Document(_) => {
                let place = cx.new(EditorPlace::new);
                self.add(slot, place, Content::Other, Vec::new(), window, cx);
            }
        }
        self.panels[&slot].view.clone()
    }

    fn add<P: PanelFace>(
        &mut self,
        slot: Slot,
        panel: Entity<P>,
        content: Content,
        mut events: Vec<Subscription>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = Focusable::focus_handle(&panel, cx);
        events.push(cx.on_focus_in(&focus, window, move |workspace, _, cx| workspace.focus_moved(slot, cx)));
        // The dock draws titles and marks, so it has to follow changes in the panels.
        events.push(cx.observe(&panel, |workspace, _, cx| {
            workspace.area.update(cx, |_, cx| cx.notify())
        }));
        let view: Arc<dyn PanelView> = Arc::new(panel);
        let panel = OpenPanel {
            id: view.panel_id(cx),
            view,
            content,
            _events: events,
        };
        self.panels.insert(slot, panel);
    }

    fn add_files(&mut self, slot: Slot, path: RemotePath, window: &mut Window, cx: &mut Context<Self>) {
        let (state, session) = (self.state.clone(), self.session.clone());
        let files = cx.new(|cx| FilesPanel::new(state, session, path, window, cx));
        let events = cx.subscribe_in(&files, window, move |workspace, _, event, window, cx| match event {
            FilesEvent::PathChanged => workspace.follow_path(cx),
            FilesEvent::OpenFile(path) => workspace.open_file(path, window, cx),
            FilesEvent::OpenTab(path) => workspace.open_tab(slot, path.clone(), window, cx),
            FilesEvent::OpenTerminal(path) => workspace.open_terminal(Some(path.clone()), window, cx),
        });
        self.add(slot, files.clone(), Content::Files(files), vec![events], window, cx);
        self.count_files_tabs(cx);
    }

    fn add_terminal(&mut self, slot: Slot, folder: Option<RemotePath>, window: &mut Window, cx: &mut Context<Self>) {
        let terminal = cx.new(|cx| TerminalPanel::new(self.session.clone(), folder, cx));
        self.add(slot, terminal, Content::Other, Vec::new(), window, cx);
    }

    /// The last folder tab stays open, because everything else is about its folder.
    fn count_files_tabs(&self, cx: &mut Context<Self>) {
        let tabs: Vec<_> = self.files_panels().collect();
        let can_close = tabs.len() > 1;
        for files in tabs {
            files.update(cx, |files, cx| {
                files.can_close = can_close;
                cx.notify();
            });
        }
    }

    fn files_panels(&self) -> impl Iterator<Item = Entity<FilesPanel>> {
        self.panels.values().filter_map(|panel| match &panel.content {
            Content::Files(files) => Some(files.clone()),
            _ => None,
        })
    }

    fn documents(&self) -> impl Iterator<Item = (Slot, &Entity<DocumentPanel>)> {
        self.panels.iter().filter_map(|(slot, panel)| match &panel.content {
            Content::Document(document) => Some((*slot, document)),
            _ => None,
        })
    }

    /// The names of files with changes that were not saved.
    pub fn unsaved(&self, cx: &App) -> Vec<String> {
        let changed = self.documents().map(|(_, document)| document.read(cx));
        let changed = changed.filter(|document| document.is_changed());
        changed.map(|document| document.path().name().to_owned()).collect()
    }

    fn active_files(&self) -> Option<Entity<FilesPanel>> {
        match &self.panels.get(&self.active_files)?.content {
            Content::Files(files) => Some(files.clone()),
            _ => None,
        }
    }

    fn with_files(&self, cx: &mut Context<Self>, run: impl FnOnce(&mut FilesPanel, &mut Context<FilesPanel>)) {
        if let Some(files) = self.active_files() {
            files.update(cx, run);
        }
    }

    fn focus_moved(&mut self, slot: Slot, cx: &mut Context<Self>) {
        self.focused = Some(slot);
        if matches!(slot, Slot::Files(_)) && self.active_files != slot {
            self.active_files = slot;
            self.follow_path(cx);
        }
    }

    fn follow_path(&mut self, cx: &mut Context<Self>) {
        let Some(files) = self.active_files() else { return };
        let path = files.read(cx).path().clone();
        self.address.update(cx, |address, cx| address.show(path.clone(), cx));
        if let Some(OpenPanel {
            content: Content::Places(places),
            ..
        }) = self.panels.get(&Slot::Places)
        {
            places.update(cx, |places, cx| places.set_current(path, cx));
        }
        cx.notify();
    }

    pub fn focus(&self, slot: Slot, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = self.panels.get(&slot) {
            panel.view.focus_handle(cx).focus(window, cx);
        }
    }

    /// Goes to the next panel on the screen.
    fn step_panel(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let shown: Vec<_> = self.arrangement.shown().collect();
        let Some(slot) = beside(&shown, self.focused, forward) else {
            return;
        };
        self.area.update(cx, |area, cx| area.set_zoomed_out(window, cx));
        self.focus(slot, window, cx);
        self.focused = Some(slot);
        let Some(panel) = self.panels.get(&slot).map(|panel| panel.view.focus_handle(cx)) else {
            return;
        };
        if matches!(slot, Slot::Places | Slot::Transfers) {
            // These panels are lists of buttons, so the first of them gets the focus.
            window.defer(cx, move |window, cx| {
                window.focus_next(cx);
                if !panel.contains_focused(window, cx) {
                    panel.focus(window, cx);
                }
            });
        }
    }

    /// Goes to the next tab beside the one in use.
    fn step_tab(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let used = self.focused.unwrap_or(self.active_files);
        let next = self.arrangement.groups().into_iter().find_map(|(slots, _)| {
            let holds_it = slots.contains(&used);
            holds_it.then(|| beside(slots, Some(used), forward)).flatten()
        });
        if let Some(slot) = next {
            self.show(slot, window, cx);
        }
    }

    pub fn focus_files(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus(self.active_files, window, cx);
    }

    fn on_session_event(
        &mut self,
        session: &Entity<Session>,
        event: &SessionEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            SessionEvent::TransferAsks(_) => {
                if !overlay::is_open(cx) {
                    ConflictDialog::open(session.clone(), cx);
                }
            }
            SessionEvent::TransferFailed(message) => toast::show(Toast::error(message.clone()), cx),
            SessionEvent::Reconnected => {
                toast::show(Toast::success("Connected again"), cx);
                self.focus_files(window, cx);
            }
            _ => {}
        }
        cx.notify();
    }

    fn on_places_event(
        &mut self,
        _: &Entity<PlacesPanel>,
        event: &PlacesEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            PlacesEvent::OpenRemote(path) => self.go_to(path.clone(), window, cx),
            PlacesEvent::OpenLocal(folder) => {
                self.show(Slot::Local, window, cx);
                if let Some(OpenPanel {
                    content: Content::Local(local),
                    ..
                }) = self.panels.get(&Slot::Local)
                {
                    local.update(cx, |local, cx| local.go(folder.clone(), window, cx));
                }
            }
            PlacesEvent::Bookmark => self.bookmark(cx),
            PlacesEvent::ShowTransfers => self.show(Slot::Transfers, window, cx),
        }
    }

    pub fn go_to(&mut self, path: RemotePath, window: &mut Window, cx: &mut Context<Self>) {
        self.with_files(cx, |files, cx| files.go(path, cx));
        self.focus_files(window, cx);
    }

    fn bookmark(&mut self, cx: &mut Context<Self>) {
        let Some(files) = self.active_files() else { return };
        let path = files.read(cx).path().clone();
        let mut bookmarks = self.session.read(cx).profile().bookmarks.clone();
        if bookmarks.contains(&path) || path == *self.session.read(cx).home() {
            toast::show(Toast::info(format!("{path} is in your places already")), cx);
            return;
        }
        bookmarks.push(path.clone());
        save_bookmarks(&self.state, &self.session, bookmarks, cx);
        toast::show(Toast::success(format!("{path} was added to your places")), cx);
    }

    fn open_tab(&mut self, beside: Slot, path: RemotePath, window: &mut Window, cx: &mut Context<Self>) {
        let slot = self.new_slot(Slot::Files);
        self.add_files(slot, path, window, cx);
        self.place(|layout| layout.with_tab_after(beside, slot), window, cx);
        self.focus(slot, window, cx);
    }

    fn open_terminal(&mut self, folder: Option<RemotePath>, window: &mut Window, cx: &mut Context<Self>) {
        let slot = self.new_slot(Slot::Terminal);
        self.add_terminal(slot, folder, window, cx);
        let mut open = self
            .arrangement
            .slots()
            .filter(|slot| matches!(slot, Slot::Terminal(_)));
        let neighbor = self.focused.filter(|slot| matches!(slot, Slot::Terminal(_)));
        let neighbor = neighbor
            .filter(|slot| self.arrangement.contains(*slot))
            .or_else(|| open.next());
        drop(open);
        match neighbor {
            Some(neighbor) => self.place(|layout| layout.with_tab_after(neighbor, slot), window, cx),
            None => self.place_new(slot, window, cx),
        }
        self.focus(slot, window, cx);
    }

    fn open_file(&mut self, path: &RemotePath, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.documents().find(|(_, document)| document.read(cx).path() == path);
        if let Some(slot) = open.map(|(slot, _)| slot) {
            self.show(slot, window, cx);
            return;
        }
        let slot = self.new_slot(Slot::Document);
        let session = self.session.clone();
        let document = cx.new(|cx| DocumentPanel::new(session, path.clone(), window, cx));
        let events = cx.subscribe_in(&document, window, move |workspace, _, event, window, cx| match event {
            DocumentEvent::Close => workspace.close(slot, window, cx),
            DocumentEvent::Open(path) => workspace.open_file(path, window, cx),
        });
        self.add(
            slot,
            document.clone(),
            Content::Document(document),
            vec![events],
            window,
            cx,
        );
        let files = self.active_files;
        self.place(|layout| layout.with_split_or_tab(files, slot), window, cx);
        self.focus(slot, window, cx);
    }

    fn focused_document(&self) -> Option<Entity<DocumentPanel>> {
        match &self.panels.get(&self.focused?)?.content {
            Content::Document(document) => Some(document.clone()),
            _ => None,
        }
    }

    fn save_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(document) = self.focused_document() {
            document.update(cx, |document, cx| document.save(window, cx));
        }
    }

    fn toggle_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(document) = self.focused_document() {
            document.update(cx, |document, cx| document.toggle_preview(window, cx));
        }
    }
}

/// The neighbor of a panel, going around at the ends.
fn beside(slots: &[Slot], slot: Option<Slot>, forward: bool) -> Option<Slot> {
    let count = slots.len();
    let index = slot.and_then(|slot| slots.iter().position(|other| *other == slot));
    let next = match (index, forward) {
        (Some(index), true) => (index + 1) % count,
        (Some(index), false) => (index + count - 1) % count,
        (None, _) => 0,
    };
    slots.get(next).copied()
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lost = self.session.read(cx).is_lost().then(|| {
            let reconnect = Button::new("reconnect", "Reconnect")
                .primary()
                .on_click(cx.listener(|_, _, _, cx| cx.emit(WorkspaceEvent::Reconnect)));
            let text = "The connection was lost. Open files keep your changes. Transfers that stop can be tried again.";
            line()
                .flex_none()
                .p(px(8.))
                .child(div().flex_1().min_w_0().child(Notice::warning(text)))
                .child(reconnect)
        });
        div()
            .flex()
            .flex_col()
            .size_full()
            .children(lost)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .children(self.is_loaded.then(|| self.stage.clone())),
            )
            .child(self.status_bar(cx))
    }
}

#[cfg(test)]
#[path = "../../tests/screens/workspace/mod.rs"]
mod tests;
