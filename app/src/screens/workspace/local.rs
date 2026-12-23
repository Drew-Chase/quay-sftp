use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, Task, Window,
    base::dock::{Panel, PanelEvent},
    component::input::{InputEvent, InputState},
    div, px,
};
use quay_core::{Entry, RemotePath};
use quay_storage::FileView;
use quay_ui::{
    dock::PanelFace,
    empty_state::EmptyState,
    prelude::*,
    text_field::text_state,
    toast::{self, Toast},
};

use super::file_list::{Browse, DraggedFiles, ListState, file_list};
use crate::commands::{self, *};
use crate::screens::dialogs::NameDialog;
use crate::screens::sentence;
use crate::services::usual_download_folder;
use crate::session::listing::{Column, Listing, Row};
use crate::session::{Session, SessionEvent, local};
use crate::state::AppState;

/// Asks for an upload to the folder that is open on the server.
pub struct Upload(pub Vec<PathBuf>);

/// Files on this computer, to drag to and from the server.
pub struct LocalPanel {
    session: Entity<Session>,
    folder: PathBuf,
    back: Vec<PathBuf>,
    forward: Vec<PathBuf>,
    listing: Listing,
    problem: Option<String>,
    list: ListState,
    address: Entity<InputState>,
    loading: Option<Task<()>>,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<PanelEvent> for LocalPanel {}
impl EventEmitter<Upload> for LocalPanel {}

impl LocalPanel {
    pub fn new(state: &AppState, session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = state.settings.read(cx).current();
        let folder = settings.download_folder.clone().or_else(usual_download_folder);
        let folder = folder.unwrap_or_else(|| PathBuf::from("/"));
        let shows_hidden = settings.show_hidden_files;
        let address = text_state(folder.display().to_string(), "Folder on this computer", window, cx);
        let subscriptions = [
            cx.subscribe(&session, |panel: &mut Self, _, event, cx| match event {
                SessionEvent::LocalChanged(folder) if *folder == panel.folder => panel.load(true, cx),
                _ => {}
            }),
            cx.observe(&state.settings, |panel, settings, cx| {
                panel.listing.show_hidden(settings.read(cx).current().show_hidden_files);
                cx.notify();
            }),
            cx.subscribe_in(&address, window, |panel, address, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    let typed = PathBuf::from(address.read(cx).value().trim());
                    panel.go(typed, window, cx);
                    panel.list.focus.clone().focus(window, cx);
                }
            }),
        ];
        let mut panel = Self {
            session,
            folder,
            back: Vec::new(),
            forward: Vec::new(),
            listing: Listing::new(shows_hidden),
            problem: None,
            list: ListState::new(cx.focus_handle()),
            address,
            loading: None,
            _subscriptions: subscriptions,
        };
        panel.load(false, cx);
        panel
    }

    pub fn go(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if folder != self.folder {
            self.back.push(self.folder.clone());
            self.forward.clear();
        }
        self.arrive(folder, window, cx);
    }

    fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(folder) = self.back.pop() {
            self.forward.push(self.folder.clone());
            self.arrive(folder, window, cx);
        }
    }

    fn go_forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(folder) = self.forward.pop() {
            self.back.push(self.folder.clone());
            self.arrive(folder, window, cx);
        }
    }

    fn arrive(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.folder = folder;
        let text = self.folder.display().to_string();
        self.address
            .update(cx, |address, cx| address.set_value(text, window, cx));
        self.listing.open(Vec::new());
        self.list.scroll_to_top();
        self.load(false, cx);
    }

    fn load(&mut self, is_refresh: bool, cx: &mut Context<Self>) {
        let folder = self.folder.clone();
        let reading = cx.background_executor().spawn(async move { local::list(&folder) });
        self.loading = Some(cx.spawn(async move |panel, cx| {
            let outcome = reading.await;
            let _ = panel.update(cx, |panel, cx| {
                panel.problem = outcome.as_ref().err().map(|error| sentence(&error.to_string()));
                match outcome {
                    Ok(entries) if is_refresh => panel.listing.refresh(entries),
                    Ok(entries) => panel.listing.open(entries),
                    Err(_) => {}
                }
                cx.notify();
            });
        }));
    }

    fn go_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(parent) = self.folder.parent().map(Path::to_owned) {
            self.go(parent, window, cx);
        }
    }

    fn selected_paths(&self) -> Vec<PathBuf> {
        let rows = self.listing.selected_top();
        rows.iter().map(|row| self.folder.join(&row.entry.name)).collect()
    }

    fn upload(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let paths = self.selected_paths();
        if !paths.is_empty() {
            cx.emit(Upload(paths));
        }
    }

    fn change(&mut self, work: impl FnOnce() -> std::io::Result<()> + Send + 'static, cx: &mut Context<Self>) {
        let changing = cx.background_executor().spawn(async move { work() });
        cx.spawn(async move |panel, cx| {
            let outcome = changing.await;
            let _ = panel.update(cx, |panel, cx| {
                if let Err(error) = outcome {
                    toast::show(Toast::error(sentence(&error.to_string())), cx);
                }
                panel.load(true, cx);
            });
        })
        .detach();
    }

    fn new_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (panel, folder) = (cx.weak_entity(), self.folder.clone());
        let run = move |name: String, _: &mut Window, cx: &mut App| {
            let path = folder.join(name);
            let _ = panel.update(cx, |panel, cx| panel.change(move || std::fs::create_dir(path), cx));
        };
        NameDialog::open("New folder on this computer", "Create", "", run, window, cx);
    }

    fn rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.listing.cursor_row() else { return };
        let (panel, folder, name) = (cx.weak_entity(), self.folder.clone(), row.entry.name.clone());
        let title = format!("Rename {name}");
        let from = folder.join(&name);
        let run = move |name: String, _: &mut Window, cx: &mut App| {
            let (from, to) = (from.clone(), folder.join(name));
            let _ = panel.update(cx, |panel, cx| panel.change(move || local::rename(&from, &to), cx));
        };
        NameDialog::open(title, "Rename", &name, run, window, cx);
    }
}

impl Browse for LocalPanel {
    fn listing(&self) -> &Listing {
        &self.listing
    }

    fn listing_mut(&mut self) -> &mut Listing {
        &mut self.listing
    }

    fn list_state(&mut self) -> &mut ListState {
        &mut self.list
    }

    fn columns(&self) -> &'static [Column] {
        &[Column::Name, Column::Size, Column::Modified]
    }

    fn view(&self, _: &App) -> FileView {
        FileView::List
    }

    fn open_row(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.listing.rows().get(index) else {
            return;
        };
        let path = self.folder.join(&row.entry.name);
        if row.entry.is_folder() {
            self.go(path, window, cx);
        } else {
            cx.open_with_system(&path);
        }
    }

    fn toggle_folder(&mut self, _: usize, _: &mut Window, _: &mut Context<Self>) {}

    fn menu(&self, this: &Entity<Self>, _: &App) -> Menu {
        let item = |label: &'static str, mark: Icon, run: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let this = this.clone();
            MenuItem::new(label)
                .icon(mark)
                .on_select(move |_, window, cx| this.update(cx, |panel, cx| run(panel, window, cx)))
        };
        let selected = self.listing.selected_keys().len();
        let mut menu = Menu::new();
        if selected > 0 {
            menu = menu
                .item(item("Upload", Icon::Upload, Self::upload))
                .item(item("Rename", Icon::Edit, Self::rename).disabled(selected > 1))
                .item(item("Show in file manager", Icon::External, |panel, _, cx| {
                    if let Some(path) = panel.selected_paths().first() {
                        cx.reveal_path(path);
                    }
                }))
                .separator();
        }
        menu.item(item("New folder", Icon::FolderPlus, Self::new_folder))
            .item(item("Refresh", Icon::Refresh, |panel, _, cx| panel.load(true, cx)))
    }

    fn dragged(&self, rows: &[Row], _: &mut Context<Self>) -> DraggedFiles {
        let paths = rows.iter().map(|row| self.folder.join(&row.entry.name));
        DraggedFiles::Local(Rc::new(paths.collect()))
    }

    fn can_drop(&self, dragged: &DraggedFiles, _: &App) -> bool {
        matches!(dragged, DraggedFiles::Remote { session, .. } if *session == self.session.entity_id())
    }

    fn drop_files(&mut self, dragged: &DraggedFiles, onto: Option<&Row>, _: &mut Window, cx: &mut Context<Self>) {
        let DraggedFiles::Remote { groups, .. } = dragged else {
            return;
        };
        let into = onto.map_or_else(|| self.folder.clone(), |row| self.folder.join(&row.entry.name));
        let groups: &Vec<(RemotePath, Vec<Entry>)> = groups;
        for (folder, entries) in groups {
            self.session.read(cx).download(folder, entries, &into);
        }
    }

    fn drop_external(&mut self, _: &[PathBuf], _: Option<&Row>, _: &mut Window, cx: &mut Context<Self>) {
        toast::show(Toast::info("Drop files on the server's side to upload them"), cx);
    }
}

impl Focusable for LocalPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.list.focus.clone()
    }
}

impl Panel for LocalPanel {
    fn panel_name(&self) -> &'static str {
        "Local files"
    }
}

impl PanelFace for LocalPanel {
    fn title(&self, _: &App) -> SharedString {
        "Local files".into()
    }

    fn mark(&self, _: &App) -> Option<Icon> {
        Some(Icon::Device)
    }
}

impl Render for LocalPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let has_selection = !self.listing.selected_keys().is_empty();
        let bar = line()
            .flex_none()
            .h(px(46.))
            .px(px(12.))
            .gap(px(8.))
            .line_below(cx)
            .child(
                IconButton::new("local-up", Icon::Up, "Up one folder")
                    .on_click(cx.listener(|panel, _, window, cx| panel.go_up(window, cx))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(TextField::new(&self.address).accessible_label("Folder on this computer")),
            )
            .child(
                Button::new("local-upload", "Upload")
                    .icon(Icon::Upload)
                    .icon_only(self.list.width() < px(420.))
                    .disabled(!has_selection)
                    .on_click(cx.listener(|panel, _, window, cx| panel.upload(window, cx))),
            );
        let content: AnyElement = match &self.problem {
            Some(problem) => EmptyState::new(Icon::Alert, "This folder can't be shown")
                .text(problem.clone())
                .into_any_element(),
            None => file_list(self, window, cx),
        };
        div()
            .key_context(commands::FILES)
            .flex()
            .flex_col()
            .size_full()
            .on_action(cx.listener(|panel, _: &Rename, window, cx| panel.rename(window, cx)))
            .on_action(cx.listener(|panel, _: &NewFolder, window, cx| panel.new_folder(window, cx)))
            .on_action(cx.listener(|panel, _: &GoUp, window, cx| panel.go_up(window, cx)))
            .on_action(cx.listener(|panel, _: &GoBack, window, cx| panel.go_back(window, cx)))
            .on_action(cx.listener(|panel, _: &GoForward, window, cx| panel.go_forward(window, cx)))
            .on_mouse_down(
                BACK_BUTTON,
                cx.listener(|panel, _, window, cx| {
                    cx.stop_propagation();
                    panel.go_back(window, cx);
                }),
            )
            .on_mouse_down(
                FORWARD_BUTTON,
                cx.listener(|panel, _, window, cx| {
                    cx.stop_propagation();
                    panel.go_forward(window, cx);
                }),
            )
            .on_action(cx.listener(|panel, _: &Refresh, _, cx| panel.load(true, cx)))
            // Local files are only removed in the system's own file manager, which has a trash.
            .on_action(cx.listener(|_, _: &Delete, _, cx| {
                toast::show(Toast::info("Delete local files in your file manager"), cx);
            }))
            .on_action(cx.listener(|panel, _: &SelectAll, _, cx| {
                panel.listing.select_all();
                cx.notify();
            }))
            .child(bar)
            .child(content)
    }
}
