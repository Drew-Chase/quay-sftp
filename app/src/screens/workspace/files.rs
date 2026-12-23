use std::path::PathBuf;

use gpui_kit::{
    App, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, Task, Window,
    base::dock::{Panel, PanelEvent},
    component::input::{InputEvent, InputState},
    div,
    prelude::FluentBuilder,
    px,
};
use quay_core::{Entry, EntryKind, Permissions, RemoteFs, RemotePath, Result, remove_all};
use quay_storage::FileView;
use quay_ui::{
    dock::PanelFace,
    empty_state::EmptyState,
    layout::separator,
    prelude::*,
    segmented::SegmentedControl,
    text_field::text_state,
    toast::{self, Toast},
};

use super::file_list::{Browse, DraggedFiles, ListState, file_list};
use crate::commands::{self, *};
use crate::format;
use crate::screens::dialogs::{ConfirmDialog, NameDialog, PermissionsDialog};
use crate::screens::sentence;
use crate::services::{Running, usual_download_folder};
use crate::session::listing::{Column, Listing, Row};
use crate::session::{Session, SessionEvent};
use crate::state::AppState;

const WIDE_TOOLBAR: f32 = 720.;
/// The buttons with their names and the summary beside them.
const TOOLBAR_WITH_SUMMARY: f32 = 940.;
const NARROW_TOOLBAR: f32 = 430.;

pub enum FilesEvent {
    PathChanged,
    OpenFile(RemotePath),
    OpenTab(RemotePath),
    OpenTerminal(RemotePath),
}

enum Load {
    Loading,
    Ready,
    Failed(String),
}

/// One tab that shows a folder on the server.
pub struct FilesPanel {
    state: AppState,
    session: Entity<Session>,
    path: RemotePath,
    back: Vec<RemotePath>,
    forward: Vec<RemotePath>,
    listing: Listing,
    load: Load,
    loaded_at: Option<jiff::Timestamp>,
    list: ListState,
    filter: Entity<InputState>,
    shows_filter: bool,
    pub can_close: bool,
    /// Selected once the folder was read again, such as a new file.
    select_next: Option<String>,
    loading: Option<Task<()>>,
    needs_reload: bool,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<PanelEvent> for FilesPanel {}
impl EventEmitter<FilesEvent> for FilesPanel {}

impl FilesPanel {
    pub fn new(
        state: AppState,
        session: Entity<Session>,
        path: RemotePath,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let filter = text_state("", "Filter by name", window, cx);
        let subscriptions = [
            cx.subscribe(&session, |files, _, event, cx| match event {
                SessionEvent::RemoteChanged(folder) if files.shows(folder) => files.reload(cx),
                SessionEvent::Reconnected => files.reload(cx),
                _ => {}
            }),
            cx.observe(&state.settings, |files, settings, cx| {
                let settings = settings.read(cx).current();
                let (shows_hidden, is_tree) = (settings.show_hidden_files, settings.file_view == FileView::Tree);
                files.listing.show_hidden(shows_hidden);
                if !is_tree {
                    files.listing.collapse_all();
                }
                cx.notify();
            }),
            cx.subscribe_in(
                &filter,
                window,
                |files, filter, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => {
                        let text = filter.read(cx).value().to_string();
                        files.listing.set_filter(&text);
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } => files.list.focus.clone().focus(window, cx),
                    _ => {}
                },
            ),
        ];
        let mut files = Self {
            listing: Listing::new(state.settings.read(cx).current().show_hidden_files),
            list: ListState::new(cx.focus_handle()),
            state,
            session,
            path,
            back: Vec::new(),
            forward: Vec::new(),
            load: Load::Loading,
            loaded_at: None,
            filter,
            shows_filter: false,
            can_close: false,
            select_next: None,
            loading: None,
            needs_reload: false,
            _subscriptions: subscriptions,
        };
        files.start_loading(false, cx);
        files
    }

    pub fn path(&self) -> &RemotePath {
        &self.path
    }

    pub fn listing(&self) -> &Listing {
        &self.listing
    }

    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    fn shows(&self, folder: &RemotePath) -> bool {
        folder.is_within(&self.path)
            && (*folder == self.path
                || self
                    .listing
                    .expanded_keys()
                    .iter()
                    .any(|key| self.path_of(key).is_ok_and(|path| path == *folder)))
    }

    fn path_of(&self, key: &str) -> std::result::Result<RemotePath, ()> {
        let mut parts = key.split('/').filter(|part| !part.is_empty());
        parts.try_fold(self.path.clone(), |path, part| path.join(part).map_err(|_| ()))
    }

    pub fn go(&mut self, path: RemotePath, cx: &mut Context<Self>) {
        if path == self.path {
            self.reload(cx);
            return;
        }
        self.back.push(std::mem::replace(&mut self.path, path));
        self.forward.clear();
        self.arrive(cx);
    }

    fn arrive(&mut self, cx: &mut Context<Self>) {
        self.load = Load::Loading;
        self.select_next = None;
        self.listing.open(Vec::new());
        self.list.scroll_to_top();
        self.start_loading(false, cx);
        cx.emit(FilesEvent::PathChanged);
    }

    pub fn go_back(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.back.pop() {
            self.forward.push(std::mem::replace(&mut self.path, path));
            self.arrive(cx);
        }
    }

    pub fn go_forward(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.forward.pop() {
            self.back.push(std::mem::replace(&mut self.path, path));
            self.arrive(cx);
        }
    }

    pub fn go_up(&mut self, cx: &mut Context<Self>) {
        if let Some(parent) = self.path.parent() {
            let left = self.path.name().to_owned();
            self.go(parent, cx);
            self.select_next = Some(left);
        }
    }

    pub fn go_home(&mut self, cx: &mut Context<Self>) {
        let home = self.session.read(cx).home().clone();
        self.go(home, cx);
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        // Many transfers can end in a row. Each finished listing is shown before the next one starts.
        if self.loading.is_some() {
            self.needs_reload = true;
        } else {
            self.start_loading(true, cx);
        }
    }

    fn start_loading(&mut self, is_refresh: bool, cx: &mut Context<Self>) {
        self.needs_reload = false;
        let expanded = if is_refresh {
            self.listing.expanded_keys()
        } else {
            Vec::new()
        };
        let expanded: Vec<_> = expanded
            .into_iter()
            .filter_map(|key| Some((self.path_of(&key).ok()?, key)))
            .collect();
        let folder = self.path.clone();
        let listing = self.session.read(cx).run(|fs| async move {
            let entries = fs.list(&folder).await?;
            let mut inside = Vec::new();
            for (path, key) in expanded {
                inside.push((key, fs.list(&path).await.ok()));
            }
            Ok((entries, inside))
        });
        self.loading = Some(cx.spawn(async move |files, cx| {
            let outcome = listing.await;
            let _ = files.update(cx, |files, cx| files.loaded(outcome, is_refresh, cx));
        }));
        cx.notify();
    }

    #[allow(clippy::type_complexity)]
    fn loaded(
        &mut self,
        outcome: Result<(Vec<Entry>, Vec<(String, Option<Vec<Entry>>)>)>,
        is_refresh: bool,
        cx: &mut Context<Self>,
    ) {
        self.loading = None;
        match outcome {
            Ok((entries, inside)) => {
                self.load = Load::Ready;
                self.loaded_at = Some(jiff::Timestamp::now());
                match is_refresh {
                    true => self.listing.refresh(entries),
                    false => self.listing.open(entries),
                }
                for (key, entries) in inside {
                    match entries {
                        Some(entries) => self.listing.expand(&key, entries),
                        None => self.listing.collapse(&key),
                    }
                }
                if let Some(name) = self.select_next.take() {
                    self.listing.select_name(&name);
                }
            }
            Err(error) => {
                self.session.update(cx, |session, cx| session.heard(&error, cx));
                self.load = Load::Failed(sentence(&error.to_string()));
            }
        }
        if self.needs_reload {
            self.start_loading(true, cx);
        }
        cx.notify();
    }

    /// Runs a change on the server, reads the folder again and reports what went wrong.
    fn change<F>(
        &mut self,
        select: Option<String>,
        work: impl FnOnce(std::sync::Arc<dyn RemoteFs>) -> F,
        cx: &mut Context<Self>,
    ) where
        F: Future<Output = Result<()>> + Send + 'static,
    {
        let changing: Running<()> = self.session.read(cx).run(work);
        let folder = self.path.clone();
        cx.spawn(async move |files, cx| {
            let outcome = changing.await;
            let _ = files.update(cx, |files, cx| {
                files.session.update(cx, |session, cx| {
                    if let Err(error) = &outcome {
                        toast::show(Toast::error(sentence(&error.to_string())), cx);
                        session.heard(error, cx);
                    }
                });
                if files.path == folder {
                    files.select_next = select.filter(|_| outcome.is_ok());
                    files.reload(cx);
                }
            });
        })
        .detach();
    }

    pub fn new_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.create(
            "New folder",
            |fs, path| async move { fs.create_folder(&path).await },
            window,
            cx,
        );
    }

    pub fn new_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.create(
            "New file",
            |fs, path| async move { fs.create_file(&path).await },
            window,
            cx,
        );
    }

    fn create<F>(
        &self,
        title: &'static str,
        make: fn(std::sync::Arc<dyn RemoteFs>, RemotePath) -> F,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) where
        F: Future<Output = Result<()>> + Send + 'static,
    {
        let files = cx.weak_entity();
        let folder = self.path.clone();
        let run = move |name: String, _: &mut Window, cx: &mut App| {
            let Ok(path) = folder.join(&name) else { return };
            let _ = files.update(cx, |files, cx| files.change(Some(name), |fs| make(fs, path), cx));
        };
        NameDialog::open(title, "Create", "", run, window, cx);
    }

    pub fn rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.listing.cursor_row().or(self.listing.selected().first()).cloned() else {
            return;
        };
        let Ok(from) = self.path_of(&row.key) else { return };
        let files = cx.weak_entity();
        let run = move |name: String, _: &mut Window, cx: &mut App| {
            let folder = from.parent().unwrap_or_else(RemotePath::root);
            let Ok(to) = folder.join(&name) else { return };
            if to == from {
                return;
            }
            let from = from.clone();
            let _ = files.update(cx, |files, cx| {
                files.change(Some(name), |fs| async move { fs.rename(&from, &to).await }, cx);
            });
        };
        NameDialog::open(
            format!("Rename {}", row.entry.name),
            "Rename",
            &row.entry.name,
            run,
            window,
            cx,
        );
    }

    /// The selection, grouped by the folder it is in.
    fn groups_of(&self, rows: &[Row]) -> Vec<(RemotePath, Vec<Entry>)> {
        let mut groups: Vec<(RemotePath, Vec<Entry>)> = Vec::new();
        for row in rows {
            let Ok(folder) = self.path_of(row.parent()) else {
                continue;
            };
            match groups.iter_mut().find(|(other, _)| *other == folder) {
                Some((_, entries)) => entries.push(row.entry.clone()),
                None => groups.push((folder, vec![row.entry.clone()])),
            }
        }
        groups
    }

    pub fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rows = self.listing.selected_top();
        let Some(first) = rows.first() else { return };
        let groups = self.groups_of(&rows);
        let files = cx.weak_entity();
        let run = move |_: &mut Window, cx: &mut App| {
            let groups = groups.clone();
            let _ = files.update(cx, |files, cx| {
                let work = |fs: std::sync::Arc<dyn RemoteFs>| async move {
                    for (folder, entries) in groups {
                        for entry in entries {
                            remove_all(fs.as_ref(), &folder, &entry).await?;
                        }
                    }
                    Ok(())
                };
                files.change(None, work, cx);
            });
        };
        if !self.state.settings.read(cx).current().confirm_deletion {
            run(window, cx);
            return;
        }
        let what = match rows.len() {
            1 => first.entry.name.clone(),
            count => format::count(count, "item"),
        };
        let has_folder = rows.iter().any(|row| row.entry.kind == EntryKind::Folder);
        let text = match has_folder {
            true => "It is deleted from the server with everything inside. This can't be undone.",
            false => "It is deleted from the server. This can't be undone.",
        };
        let text = if rows.len() > 1 {
            text.replacen("It is", "They are", 1)
        } else {
            text.to_owned()
        };
        ConfirmDialog::new(format!("Delete {what}?"), text, "Delete")
            .danger()
            .on_confirm(run)
            .open(window, cx);
    }

    pub fn edit_permissions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rows = self.listing.selected();
        let Some(first) = rows.first() else { return };
        let current = first.entry.permissions.unwrap_or(Permissions::from_mode(0o644));
        let title = match rows.len() {
            1 => format!("Permissions of {}", first.entry.name),
            count => format!("Permissions of {}", format::count(count, "item")),
        };
        let paths: Vec<_> = rows.iter().filter_map(|row| self.path_of(&row.key).ok()).collect();
        let files = cx.weak_entity();
        let run = move |permissions: Permissions, _: &mut Window, cx: &mut App| {
            let paths = paths.clone();
            let _ = files.update(cx, |files, cx| {
                let work = |fs: std::sync::Arc<dyn RemoteFs>| async move {
                    for path in paths {
                        fs.set_permissions(&path, permissions).await?;
                    }
                    Ok(())
                };
                files.change(None, work, cx);
            });
        };
        PermissionsDialog::open(title, current, run, window, cx);
    }

    pub fn copy_path(&self, cx: &mut Context<Self>) {
        let rows = self.listing.selected();
        let mut paths: Vec<_> = rows.iter().filter_map(|row| self.path_of(&row.key).ok()).collect();
        if paths.is_empty() {
            paths.push(self.path.clone());
        }
        let text: Vec<_> = paths.iter().map(RemotePath::as_str).collect();
        cx.write_to_clipboard(ClipboardItem::new_string(text.join("\n")));
        toast::show(
            Toast::info(format!("Copied {}", format::count(paths.len(), "path"))),
            cx,
        );
    }

    pub fn upload_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choosing = self.state.services.picker.choose_uploads();
        cx.spawn_in(window, async move |files, cx| {
            if let Some(paths) = choosing.await {
                let _ = files.update(cx, |files, cx| files.upload(&paths, None, cx));
            }
        })
        .detach();
    }

    pub fn upload_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choosing = self.state.services.picker.choose_folder("Choose a folder to upload");
        cx.spawn_in(window, async move |files, cx| {
            if let Some(path) = choosing.await {
                let _ = files.update(cx, |files, cx| files.upload(&[path], None, cx));
            }
        })
        .detach();
    }

    pub fn upload(&mut self, paths: &[PathBuf], into: Option<&RemotePath>, cx: &mut Context<Self>) {
        self.session.read(cx).upload(paths, into.unwrap_or(&self.path));
    }

    /// Downloads the selection to the usual folder.
    pub fn download(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = self.state.settings.read(cx).current().download_folder.clone();
        match chosen.or_else(usual_download_folder) {
            Some(folder) => self.download_into(&folder, cx),
            None => self.download_to(window, cx),
        }
    }

    pub fn download_to(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.listing.selected_keys().is_empty() {
            return;
        }
        let choosing = self
            .state
            .services
            .picker
            .choose_folder("Choose where to save the files");
        cx.spawn_in(window, async move |files, cx| {
            if let Some(folder) = choosing.await {
                let _ = files.update(cx, |files, cx| files.download_into(&folder, cx));
            }
        })
        .detach();
    }

    fn download_into(&mut self, into: &std::path::Path, cx: &mut Context<Self>) {
        let groups = self.groups_of(&self.listing.selected_top());
        if groups.is_empty() {
            toast::show(Toast::info("Select what you want to download first"), cx);
            return;
        }
        for (folder, entries) in groups {
            self.session.read(cx).download(&folder, &entries, into);
        }
        toast::show(Toast::info(format!("Downloading to {}", into.display())), cx);
    }

    pub fn toggle_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shows_filter = !self.shows_filter;
        if self.shows_filter {
            self.filter.read(cx).focus_handle(cx).focus(window, cx);
        } else {
            self.filter.update(cx, |filter, cx| filter.set_value("", window, cx));
            self.listing.set_filter("");
            self.list.focus.clone().focus(window, cx);
        }
        cx.notify();
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.listing.select_all();
        cx.notify();
    }

    /// Moves entries to another folder on the same server.
    fn move_into(&mut self, groups: &[(RemotePath, Vec<Entry>)], into: RemotePath, cx: &mut Context<Self>) {
        let mut moves = Vec::new();
        for (folder, entries) in groups {
            for entry in entries {
                let (Ok(from), Ok(to)) = (folder.join(&entry.name), into.join(&entry.name)) else {
                    continue;
                };
                if from != to && !into.is_within(&from) {
                    moves.push((from, to));
                }
            }
        }
        if moves.is_empty() {
            return;
        }
        let changed: Vec<_> = groups.iter().map(|(folder, _)| folder.clone()).chain([into]).collect();
        let work = |fs: std::sync::Arc<dyn RemoteFs>| async move {
            for (from, to) in moves {
                fs.rename(&from, &to).await?;
            }
            Ok(())
        };
        let moving: Running<()> = self.session.read(cx).run(work);
        let session = self.session.clone();
        cx.spawn(async move |_, cx| {
            let outcome = moving.await;
            session.update(cx, |session, cx| {
                if let Err(error) = &outcome {
                    toast::show(Toast::error(sentence(&error.to_string())), cx);
                    session.heard(error, cx);
                }
                for folder in changed {
                    cx.emit(SessionEvent::RemoteChanged(folder));
                }
            });
        })
        .detach();
    }
}

impl Browse for FilesPanel {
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
        &Column::ALL
    }

    fn view(&self, cx: &App) -> FileView {
        self.state.settings.read(cx).current().file_view
    }

    fn open_row(&mut self, index: usize, _: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.listing.rows().get(index) else {
            return;
        };
        let Ok(path) = self.path_of(&row.key) else { return };
        if row.entry.is_folder() {
            self.go(path, cx);
        } else {
            cx.emit(FilesEvent::OpenFile(path));
        }
    }

    fn toggle_folder(&mut self, index: usize, _: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.listing.rows().get(index).cloned() else {
            return;
        };
        if row.is_expanded {
            self.listing.collapse(&row.key);
            cx.notify();
            return;
        }
        let Ok(path) = self.path_of(&row.key) else { return };
        let listed_in = self.path.clone();
        let listing = self.session.read(cx).list(&path);
        cx.spawn(async move |files, cx| {
            let outcome = listing.await;
            let _ = files.update(cx, |files, cx| {
                if files.path != listed_in {
                    return;
                }
                match outcome {
                    Ok(entries) => files.listing.expand(&row.key, entries),
                    Err(error) => {
                        toast::show(Toast::error(sentence(&error.to_string())), cx);
                        files.session.update(cx, |session, cx| session.heard(&error, cx));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn menu(&self, this: &Entity<Self>, cx: &App) -> Menu {
        let item = |label: &'static str, mark: Icon, run: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let this = this.clone();
            MenuItem::new(label)
                .icon(mark)
                .on_select(move |_, window, cx| this.update(cx, |files, cx| run(files, window, cx)))
        };
        let with_keys = |item: MenuItem, action: &dyn gpui_kit::Action| match commands::shortcut_text(action) {
            Some(keys) => item.shortcut(keys),
            None => item,
        };
        let selected = self.listing.selected();
        let mut menu = Menu::new();
        if let [only] = &selected[..] {
            menu = if only.entry.is_folder() {
                menu.item(item("Open", Icon::FolderOpen, |files, window, cx| {
                    files.open_selected(window, cx)
                }))
                .item(item("Open in a new tab", Icon::Plus, |files, _, cx| {
                    if let Some(path) = files.selected_path() {
                        cx.emit(FilesEvent::OpenTab(path));
                    }
                }))
            } else {
                menu.item(item("Open", Icon::Preview, |files, window, cx| {
                    files.open_selected(window, cx)
                }))
            };
        }
        if !selected.is_empty() {
            menu = menu
                .item(with_keys(item("Download", Icon::Download, Self::download), &Download))
                .item(item("Download to a folder", Icon::Download, Self::download_to))
                .separator()
                .item(with_keys(item("Rename", Icon::Edit, Self::rename), &Rename).disabled(selected.len() > 1))
                .item(item("Change permissions", Icon::Lock, Self::edit_permissions))
                .item(with_keys(
                    item("Copy path", Icon::Copy, |files, _, cx| files.copy_path(cx)),
                    &CopyPath,
                ))
                .separator()
                .item(with_keys(item("Delete", Icon::Trash, Self::delete), &Delete).danger())
                .separator();
        }
        let has_shell = self.session.read(cx).ssh().is_some();
        menu.item(with_keys(
            item("New folder", Icon::FolderPlus, Self::new_folder),
            &NewFolder,
        ))
        .item(item("New file", Icon::FilePlus, Self::new_file))
        .item(with_keys(
            item("Upload files", Icon::Upload, Self::upload_files),
            &UploadFiles,
        ))
        .item(item("Upload a folder", Icon::Upload, Self::upload_folder))
        .separator()
        .item(
            item("Open terminal here", Icon::Terminal, |files, _, cx| {
                let folder = files.path.clone();
                cx.emit(FilesEvent::OpenTerminal(folder));
            })
            .disabled(!has_shell),
        )
        .item(with_keys(
            item("Refresh", Icon::Refresh, |files, _, cx| files.reload(cx)),
            &Refresh,
        ))
    }

    fn dragged(&self, rows: &[Row], _: &mut Context<Self>) -> DraggedFiles {
        DraggedFiles::Remote {
            session: self.session.entity_id(),
            groups: std::rc::Rc::new(self.groups_of(rows)),
        }
    }

    fn can_drop(&self, dragged: &DraggedFiles, _: &App) -> bool {
        match dragged {
            DraggedFiles::Local(_) => true,
            DraggedFiles::Remote { session, .. } => *session == self.session.entity_id(),
        }
    }

    fn drop_files(&mut self, dragged: &DraggedFiles, onto: Option<&Row>, _: &mut Window, cx: &mut Context<Self>) {
        let Ok(into) = self.path_of(onto.map_or("", |row| &row.key)) else {
            return;
        };
        match dragged {
            DraggedFiles::Local(paths) => self.upload(paths, Some(&into), cx),
            DraggedFiles::Remote { groups, .. } => self.move_into(groups, into, cx),
        }
    }

    fn drop_external(&mut self, paths: &[PathBuf], onto: Option<&Row>, _: &mut Window, cx: &mut Context<Self>) {
        if let Ok(into) = self.path_of(onto.map_or("", |row| &row.key)) {
            self.upload(paths, Some(&into), cx);
        }
    }
}

impl FilesPanel {
    fn selected_path(&self) -> Option<RemotePath> {
        self.path_of(&self.listing.selected().first()?.key).ok()
    }

    fn open_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(index) = self.listing.cursor() {
            self.open_row(index, window, cx);
        }
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let width = self.list.width();
        let is_measured = width > px(0.);
        let icons_only = is_measured && width < px(WIDE_TOOLBAR);
        let is_narrow = is_measured && width < px(NARROW_TOOLBAR);
        let views = [FileView::List, FileView::Grid, FileView::Tree];
        let shown = views.iter().position(|view| *view == self.view(cx));
        let settings = self.state.settings.clone();
        let views = SegmentedControl::new("view", "View", shown)
            .icon(Icon::List, "List")
            .icon(Icon::Grid, "Grid")
            .icon(Icon::Tree, "Tree")
            .on_select(move |index, _, cx| {
                let view = views[*index];
                settings.update(cx, |settings, cx| {
                    settings.change(|settings| settings.file_view = view, cx)
                });
            });
        let has_selection = !self.listing.selected_keys().is_empty();
        let fitted = |button: Button| {
            if icons_only {
                button.icon_only(true).ghost()
            } else {
                button
            }
        };
        let upload = Button::new("upload", "Upload")
            .icon(Icon::Upload)
            .on_click(cx.listener(|files, _, window, cx| files.upload_files(window, cx)));
        let download = Button::new("download", "Download")
            .icon(Icon::Download)
            .disabled(!has_selection)
            .on_click(cx.listener(|files, _, window, cx| files.download(window, cx)));
        let filter = Button::new("filter", "Filter")
            .icon(Icon::Filter)
            .selected(self.shows_filter)
            .on_click(cx.listener(|files, _, window, cx| files.toggle_filter(window, cx)));
        let status = line().flex_none().child(self.summary(cx));
        line()
            .flex_none()
            .h(px(46.))
            .px(px(12.))
            .gap(px(8.))
            .overflow_hidden()
            .line_below(cx)
            .child(self.new_button(icons_only, cx))
            .child(fitted(upload))
            .child(fitted(download))
            .when(!is_narrow, |bar| bar.child(separator(cx)).child(views))
            .when(!is_narrow, |bar| bar.child(separator(cx)).child(fitted(filter)))
            .when(!is_narrow, |bar| bar.child(self.sort_button(icons_only, cx)))
            .child(div().flex_1())
            .when(!is_measured || width >= px(TOOLBAR_WITH_SUMMARY), |bar| {
                bar.child(status)
            })
            .when(is_narrow, |bar| bar.child(self.overflow_menu(cx)))
    }

    fn new_items(&self, cx: &mut Context<Self>) -> Menu {
        let (folder, file) = (cx.entity(), cx.entity());
        Menu::new()
            .item(
                MenuItem::new("New folder")
                    .icon(Icon::FolderPlus)
                    .on_select(move |_, window, cx| {
                        folder.update(cx, |files, cx| files.new_folder(window, cx));
                    }),
            )
            .item(
                MenuItem::new("New file")
                    .icon(Icon::FilePlus)
                    .on_select(move |_, window, cx| {
                        file.update(cx, |files, cx| files.new_file(window, cx));
                    }),
            )
    }

    fn new_button(&self, icons_only: bool, cx: &mut Context<Self>) -> MenuButton {
        let menu = self.new_items(cx);
        let button = match icons_only {
            true => MenuButton::icon("new", Icon::Plus, "New"),
            false => MenuButton::field("new", "New", body("New")).field_icon(Icon::Plus),
        };
        button.menu(menu)
    }

    fn sort_items(&self, cx: &mut Context<Self>) -> Menu {
        let sorted = self.listing.column();
        let items = Column::ALL.map(|column| {
            let this = cx.entity();
            MenuItem::new(sort_name(column))
                .checked(column == sorted)
                .on_select(move |_, _, cx| {
                    this.update(cx, |files, cx| {
                        files.listing.sort_by(column);
                        cx.notify();
                    });
                })
        });
        Menu::new().items(items)
    }

    fn sort_button(&self, icons_only: bool, cx: &mut Context<Self>) -> MenuButton {
        let label = format!("Sort by {}", sort_name(self.listing.column()).to_lowercase());
        let menu = self.sort_items(cx);
        let button = match icons_only {
            true => MenuButton::icon("sort", Icon::Sort, label),
            false => MenuButton::field("sort", label.clone(), body(label)).field_icon(Icon::Sort),
        };
        button.menu(menu)
    }

    fn overflow_menu(&self, cx: &mut Context<Self>) -> MenuButton {
        let current = self.view(cx);
        let views = [
            ("List", FileView::List),
            ("Grid", FileView::Grid),
            ("Tree", FileView::Tree),
        ];
        let views = views.map(|(name, view)| {
            let settings = self.state.settings.clone();
            MenuItem::new(name).checked(view == current).on_select(move |_, _, cx| {
                settings.update(cx, |settings, cx| {
                    settings.change(|settings| settings.file_view = view, cx)
                });
            })
        });
        let filter = cx.entity();
        let filter = MenuItem::new("Filter")
            .icon(Icon::Filter)
            .on_select(move |_, window, cx| {
                filter.update(cx, |files, cx| files.toggle_filter(window, cx));
            });
        let menu = Menu::new()
            .item(filter)
            .separator()
            .heading("View")
            .items(views)
            .separator()
            .heading("Sort by");
        MenuButton::icon("more", Icon::More, "More")
            .align_right()
            .menu(menu.append(self.sort_items(cx)))
    }

    fn summary(&self, cx: &App) -> impl IntoElement + use<> {
        let count = format::count(self.listing.rows().len(), "item");
        let selected = self.listing.selected_keys().len();
        let time = self
            .loaded_at
            .map(|time| format!(" · {}", format::clock(time)))
            .unwrap_or_default();
        code_small(format!("{count} · {selected} selected{time}")).color(cx.colors().text_3)
    }

    fn filter_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let close = IconButton::new("close-filter", Icon::Close, "Close the filter")
            .small()
            .on_click(cx.listener(|files, _, window, cx| files.toggle_filter(window, cx)));
        div().flex_none().p(px(8.)).line_below(cx).child(
            TextField::new(&self.filter)
                .icon(Icon::Search)
                .accessible_label("Filter by name")
                .suffix(close),
        )
    }

    fn content(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let is_empty = self.listing.rows().is_empty();
        match &self.load {
            Load::Failed(reason) => {
                let retry = Button::new("retry", "Try again")
                    .icon(Icon::Refresh)
                    .on_click(cx.listener(|files, _, _, cx| files.reload(cx)));
                let home = Button::new("home", "Start folder")
                    .icon(Icon::Folder)
                    .on_click(cx.listener(|files, _, _, cx| files.go_home(cx)));
                EmptyState::new(Icon::Alert, "This folder can't be shown")
                    .text(reason.clone())
                    .action(line().gap(px(8.)).child(retry).child(home))
                    .into_any_element()
            }
            Load::Loading if is_empty => {
                let text = note("Loading").color(cx.colors().text_3);
                div().flex_1().p(px(18.)).child(text).into_any_element()
            }
            _ => {
                let list = file_list(self, window, cx);
                let hint = is_empty.then(|| {
                    let (title, text) = match self.listing.total() {
                        0 => ("This folder is empty", "Drop files here to upload them."),
                        _ => (
                            "Nothing to show",
                            "The filter or the setting for hidden files leaves nothing.",
                        ),
                    };
                    let hint = EmptyState::new(Icon::FolderOpen, title).text(text);
                    div().absolute().top(px(80.)).left_0().right_0().child(hint)
                });
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .child(list)
                    .children(hint)
                    .into_any_element()
            }
        }
    }
}

fn sort_name(column: Column) -> &'static str {
    match column {
        Column::Permissions => "Permissions",
        column => column.title(),
    }
}

impl Focusable for FilesPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.list.focus.clone()
    }
}

impl Panel for FilesPanel {
    fn panel_name(&self) -> &'static str {
        "Files"
    }

    fn closable(&self, _: &App) -> bool {
        self.can_close
    }
}

impl PanelFace for FilesPanel {
    fn title(&self, _: &App) -> SharedString {
        match self.path.name() {
            "" => "/".into(),
            name => name.to_owned().into(),
        }
    }

    fn mark(&self, _: &App) -> Option<Icon> {
        Some(Icon::Folder)
    }

    fn has_close_button(&self, _: &App) -> bool {
        self.can_close
    }
}

impl Render for FilesPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = self.content(window, cx);
        div()
            .key_context(commands::FILES)
            .flex()
            .flex_col()
            .size_full()
            .on_action(cx.listener(|files, _: &Rename, window, cx| files.rename(window, cx)))
            .on_action(cx.listener(|files, _: &Delete, window, cx| files.delete(window, cx)))
            .on_action(cx.listener(|files, _: &SelectAll, _, cx| files.select_all(cx)))
            .on_action(cx.listener(|files, _: &CopyPath, _, cx| files.copy_path(cx)))
            .on_action(cx.listener(|files, _: &ToggleFilter, window, cx| files.toggle_filter(window, cx)))
            .on_mouse_down(
                BACK_BUTTON,
                cx.listener(|files, _, _, cx| {
                    cx.stop_propagation();
                    files.go_back(cx);
                }),
            )
            .on_mouse_down(
                FORWARD_BUTTON,
                cx.listener(|files, _, _, cx| {
                    cx.stop_propagation();
                    files.go_forward(cx);
                }),
            )
            .child(self.toolbar(cx))
            .when(self.shows_filter, |panel| panel.child(self.filter_bar(cx)))
            .child(content)
    }
}
