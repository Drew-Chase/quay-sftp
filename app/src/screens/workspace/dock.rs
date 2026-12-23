use std::rc::Rc;
use std::time::Duration;

use gpui_kit::{
    Axis, Context, Entity, IsZero, WeakEntity, Window,
    base::dock::{DockArea, DockEvent, DockLayout, DockPlacement, PaneNode, PaneRef, PanelId, PanelState},
    px,
};
use quay_ui::{
    dock::{HidePanel, PanelFace, TabMenus, dock_area},
    prelude::{Icon, Menu, MenuItem},
};

use super::arrangement::{Arrangement, Direction, Part, Slot};
use super::layouts::{BeforeHiding, Preset, filled, read_layout, with_panel, write_layout};
use super::{Content, Workspace};

const SAVE_DELAY: Duration = Duration::from_millis(500);

impl Workspace {
    pub(super) fn new_area(window: &mut Window, cx: &mut Context<Self>) -> Entity<DockArea> {
        let area = dock_area("workspace", None, tab_menus(&cx.weak_entity()), window, cx);
        area.update(cx, |area, cx| area.set_center_emptiable(true, window, cx));
        area
    }

    pub(super) fn load_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let reading = self.state.services.with_storage(|storage| storage.layout());
        cx.spawn_in(window, async move |workspace, cx| {
            let saved = reading.wait().await.flatten().and_then(read_layout);
            let _ = workspace.update_in(cx, |workspace, window, cx| {
                let (layout, before_hiding) =
                    saved.unwrap_or_else(|| (Preset::FilesOnly.arrangement(), BeforeHiding::new()));
                workspace.before_hiding = before_hiding;
                workspace.is_loaded = true;
                workspace.rebuild(layout, window, cx);
                workspace.follow_path(cx);
                workspace.focus_files(window, cx);
            });
        })
        .detach();
    }

    /// Changes the layout as it is now, with the sizes on the screen.
    pub(super) fn place(
        &mut self,
        change: impl FnOnce(Arrangement) -> Arrangement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self.capture(cx).unwrap_or_else(|| self.arrangement.clone());
        self.rebuild(change(current), window, cx);
    }

    /// Shows a panel that is not in the layout.
    pub(super) fn place_new(&mut self, slot: Slot, window: &mut Window, cx: &mut Context<Self>) {
        let remembered = self.before_hiding.remove(&slot);
        let files = self.active_files;
        self.place(
            |layout| with_panel(layout, slot, remembered.as_ref(), files),
            window,
            cx,
        );
    }

    pub(super) fn rebuild(&mut self, arrangement: Arrangement, window: &mut Window, cx: &mut Context<Self>) {
        self.is_placing = true;
        let layout = self.dock_layout(&arrangement, window, cx);
        self.arrangement = arrangement;
        self.area.update(cx, |area, cx| {
            area.set_zoomed_out(window, cx);
            area.set_center(layout, window, cx);
        });
        // The dock reports the change after this update.
        cx.defer_in(window, |workspace, _, cx| {
            workspace.is_placing = false;
            workspace.layout_changed(cx);
        });
        cx.notify();
    }

    fn dock_layout(&mut self, arrangement: &Arrangement, window: &mut Window, cx: &mut Context<Self>) -> DockLayout {
        match arrangement {
            Arrangement::Tabs { slots, active } => {
                let mut tabs = DockLayout::tabs();
                for slot in slots {
                    tabs = tabs.panel_view(self.panel(*slot, window, cx), cx);
                }
                tabs.active_index(*active)
            }
            Arrangement::Split { direction, parts } => {
                let mut split = match direction {
                    Direction::Row => DockLayout::h_split(),
                    Direction::Column => DockLayout::v_split(),
                };
                for part in parts {
                    split = split.child(self.dock_layout(&part.content, window, cx), Some(px(part.size)));
                }
                split
            }
        }
    }

    fn slot_of(&self, panel: PanelId) -> Option<Slot> {
        let mut panels = self.panels.iter();
        panels.find(|(_, open)| open.id == panel).map(|(slot, _)| *slot)
    }

    fn capture(&self, cx: &Context<Self>) -> Option<Arrangement> {
        let area = self.area.read(cx);
        if area.bounds().size.is_zero() {
            return None;
        }
        let measured = area.dump(cx).center;
        let root = area.layout(DockPlacement::Center)?.root();
        read_node(root, &measured, &|panel| self.slot_of(panel))?.keep(&|_| true)
    }

    pub(super) fn on_dock_event(
        &mut self,
        _: &Entity<DockArea>,
        event: &DockEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(event, DockEvent::LayoutChanged) || self.is_placing || !self.is_loaded {
            return;
        }
        let Some(now) = self.capture(cx) else { return };
        // What the dock lost since the last look was closed by its tab.
        let closed: Vec<_> = self.arrangement.slots().filter(|slot| !now.contains(*slot)).collect();
        self.arrangement = now;
        for slot in &closed {
            self.panels.remove(slot);
        }
        if !closed.is_empty() {
            self.count_files_tabs(cx);
            if self.focused.is_some_and(|slot| closed.contains(&slot)) {
                self.focused = None;
                cx.defer_in(window, |workspace, window, cx| workspace.focus_files(window, cx));
            }
        }
        self.layout_changed(cx);
    }

    fn layout_changed(&mut self, cx: &mut Context<Self>) {
        self.choose_active_files(cx);
        self.saving = Some(cx.spawn(async move |workspace, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            let _ = workspace.update(cx, |workspace, cx| {
                workspace.write_layout(cx);
                if let Some(finished) = workspace.saving.take() {
                    finished.detach();
                }
            });
        }));
        cx.notify();
    }

    /// Follows the folder tab in front, also when it got there without the focus.
    fn choose_active_files(&mut self, cx: &mut Context<Self>) {
        let is_files = |slot: &Slot| matches!(slot, Slot::Files(_));
        let shown: Vec<_> = self.arrangement.shown().filter(is_files).collect();
        if shown.contains(&self.active_files) {
            return;
        }
        let next = shown
            .first()
            .copied()
            .or_else(|| self.arrangement.slots().find(is_files));
        if let Some(next) = next {
            self.active_files = next;
            self.follow_path(cx);
        }
    }

    fn write_layout(&mut self, cx: &mut Context<Self>) {
        let Some(layout) = self
            .capture(cx)
            .and_then(|layout| write_layout(layout, &self.before_hiding))
        else {
            return;
        };
        if self.saved.as_ref() == Some(&layout) {
            return;
        }
        self.saved = Some(layout.clone());
        let writing = self
            .state
            .services
            .with_storage(move |storage| storage.save_layout(&layout));
        cx.background_executor()
            .spawn(async move {
                if let Some(Err(error)) = writing.wait().await {
                    tracing::warn!("the layout was not saved: {error}");
                }
            })
            .detach();
    }

    /// Writes a layout that still waits to be saved.
    pub fn save_now(&mut self, cx: &mut Context<Self>) {
        if self.saving.take().is_some() {
            self.write_layout(cx);
        }
    }

    pub(super) fn save_before_quitting(&mut self, cx: &mut Context<Self>) -> impl Future<Output = ()> + use<> {
        self.save_now(cx);
        // Storage works in order, so this answer comes after the layout was written.
        let written = self.state.services.with_storage(|_| ());
        async move {
            written.wait().await;
        }
    }

    pub(super) fn is_shown(&self, slot: Slot) -> bool {
        self.arrangement.shown().any(|shown| shown == slot)
    }

    pub(super) fn show(&mut self, slot: Slot, window: &mut Window, cx: &mut Context<Self>) {
        if !self.arrangement.contains(slot) {
            self.place_new(slot, window, cx);
        }
        if let Some(panel) = self.panels.get(&slot).map(|panel| panel.id) {
            self.area.update(cx, |area, cx| area.select_panel(panel, window, cx));
        }
        self.focus(slot, window, cx);
    }

    /// Takes a panel out of the layout but keeps it, such as a shell that goes on running.
    pub(super) fn hide(&mut self, slot: Slot, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.capture(cx).unwrap_or_else(|| self.arrangement.clone());
        let Some(rest) = current.clone().without(slot) else {
            return;
        };
        self.before_hiding.insert(slot, current);
        self.rebuild(rest, window, cx);
        if self.focused == Some(slot) {
            self.focus_files(window, cx);
        }
    }

    pub(super) fn toggle(&mut self, slot: Slot, window: &mut Window, cx: &mut Context<Self>) {
        match self.is_shown(slot) {
            true => self.hide(slot, window, cx),
            false => self.show(slot, window, cx),
        }
    }

    /// Every shell belongs to the one switch, so all of them come and go together.
    pub(super) fn toggle_terminals(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_terminal = |slot: &Slot| matches!(slot, Slot::Terminal(_));
        let placed = self.arrangement.slots().find(is_terminal);
        if let Some(anchor) = placed {
            let current = self.capture(cx).unwrap_or_else(|| self.arrangement.clone());
            let Some(rest) = current.clone().keep(&|slot| !is_terminal(&slot)) else {
                return;
            };
            // One of them remembers the place for all.
            let place = current.keep(&|slot| !is_terminal(&slot) || slot == anchor);
            self.before_hiding.retain(|slot, _| !is_terminal(slot));
            self.before_hiding.extend(place.map(|place| (anchor, place)));
            self.rebuild(rest, window, cx);
            return self.focus_files(window, cx);
        }
        let hidden = self.hidden_terminals();
        let Some(first) = hidden.first().copied() else {
            // The place may be left from the last time the app ran, when the shell itself is gone.
            let remembered = self.before_hiding.keys().copied().find(is_terminal);
            let slot = remembered.unwrap_or_else(|| self.new_slot(Slot::Terminal));
            return self.show(slot, window, cx);
        };
        let anchor = hidden
            .iter()
            .copied()
            .find(|slot| self.before_hiding.contains_key(slot));
        let anchor = anchor.unwrap_or(first);
        let place = self.before_hiding.remove(&anchor);
        let files = self.active_files;
        self.place(
            |layout| with_panel(layout, anchor, place.as_ref(), files).replace(anchor, &hidden, 0),
            window,
            cx,
        );
        self.focus(first, window, cx);
    }

    fn hidden_terminals(&self) -> Vec<Slot> {
        let slots = self.panels.keys().copied();
        let mut hidden: Vec<_> = slots
            .filter(|slot| matches!(slot, Slot::Terminal(_)) && !self.arrangement.contains(*slot))
            .collect();
        hidden.sort_by_key(|slot| match slot {
            Slot::Terminal(number) => *number,
            _ => 0,
        });
        hidden
    }

    /// Closes a document or another panel for good.
    pub(super) fn close(&mut self, slot: Slot, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.capture(cx).unwrap_or_else(|| self.arrangement.clone());
        if let Some(rest) = current.without(slot) {
            self.rebuild(rest, window, cx);
        }
        self.panels.remove(&slot);
        self.before_hiding.remove(&slot);
        self.count_files_tabs(cx);
        if self.focused == Some(slot) {
            self.focused = None;
            self.focus_files(window, cx);
        }
    }

    pub(super) fn close_focused(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let slot = self.focused.unwrap_or(self.active_files);
        let Some(panel) = self.panels.get(&slot) else { return };
        let may_close = match (&panel.content, slot) {
            (Content::Files(files), _) => files.read(cx).can_close,
            (Content::Document(document), _) => document
                .clone()
                .update(cx, |document, cx| document.may_close(window, cx)),
            (_, Slot::Terminal(_) | Slot::Editor) => true,
            _ => return self.hide(slot, window, cx),
        };
        if may_close {
            self.close(slot, window, cx);
        }
    }

    pub fn use_preset(&mut self, preset: Preset, window: &mut Window, cx: &mut Context<Self>) {
        let placed: Vec<_> = self.arrangement.slots().collect();
        let of_kind = |is_kind: fn(&Slot) -> bool| -> Vec<Slot> { placed.iter().copied().filter(is_kind).collect() };
        let files = of_kind(|slot| matches!(slot, Slot::Files(_)));
        let documents = of_kind(|slot| matches!(slot, Slot::Document(_)));
        let mut terminals = of_kind(|slot| matches!(slot, Slot::Terminal(_)));
        if terminals.is_empty() {
            // Hidden shells come back before a new one is started.
            terminals = self.hidden_terminals();
        }
        self.before_hiding.clear();
        self.rebuild(filled(preset.arrangement(), &files, &terminals, &documents), window, cx);
        self.focus_files(window, cx);
    }
}

fn tab_menus(workspace: &WeakEntity<Workspace>) -> TabMenus {
    let (hiding, adding) = (workspace.clone(), workspace.clone());
    let presets = workspace.clone();
    TabMenus::new()
        .hide(move |panel, cx| {
            let workspace = hiding.upgrade()?;
            let slot = workspace.read(cx).slot_of(panel)?;
            if !matches!(slot, Slot::Places | Slot::Local | Slot::Transfers) {
                return None;
            }
            let hide: HidePanel = Rc::new(move |window, cx| {
                workspace.update(cx, |workspace, cx| workspace.hide(slot, window, cx));
            });
            Some(hide)
        })
        .add_button(move |panel, cx| {
            let workspace = adding.upgrade()?;
            let slot = workspace.read(cx).slot_of(panel)?;
            let label = match slot {
                Slot::Files(_) => "New folder tab",
                Slot::Terminal(_) => "New terminal",
                _ => return None,
            };
            let add: HidePanel = Rc::new(move |window, cx| {
                workspace.update(cx, |workspace, cx| {
                    workspace.focused = Some(slot);
                    workspace.add_like(slot, window, cx);
                });
            });
            Some((label.into(), add))
        })
        .more(move |_| preset_items(&presets))
}

impl Workspace {
    fn add_like(&mut self, slot: Slot, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(slot, Slot::Terminal(_)) {
            return self.open_terminal(None, window, cx);
        }
        let home = self.session.read(cx).home().clone();
        self.open_tab(slot, home, window, cx);
    }
}

pub(super) fn preset_items(workspace: &WeakEntity<Workspace>) -> Menu {
    let items = Preset::ALL.map(|preset| {
        let workspace = workspace.clone();
        MenuItem::new(preset.name())
            .icon(Icon::Panels)
            .on_select(move |_, window, cx| {
                let _ = workspace.update(cx, |workspace, cx| workspace.use_preset(preset, window, cx));
            })
    });
    Menu::new().heading("Layout").items(items)
}

fn read_node(
    node: &PaneNode,
    measured: &PanelState,
    slot_of: &impl Fn(PanelId) -> Option<Slot>,
) -> Option<Arrangement> {
    match node.kind() {
        PaneRef::Tabs { panels, active_ix } => Some(Arrangement::Tabs {
            slots: panels.iter().filter_map(|panel| slot_of(*panel)).collect(),
            active: active_ix,
        }),
        PaneRef::Split { axis, children, .. } => {
            let sizes = measured.info.sizes()?;
            let children = children.iter().zip(&measured.children).zip(sizes);
            let parts = children.map(|((child, measured), size)| {
                Some(Part {
                    size: f32::from(*size),
                    content: read_node(child, measured, slot_of)?,
                })
            });
            Some(Arrangement::Split {
                direction: match axis {
                    Axis::Horizontal => Direction::Row,
                    Axis::Vertical => Direction::Column,
                },
                parts: parts.collect::<Option<_>>()?,
            })
        }
    }
}
