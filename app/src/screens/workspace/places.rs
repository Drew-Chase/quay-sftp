use std::path::PathBuf;

use gpui_kit::{
    App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, StatefulInteractiveElement, Styled, Subscription, Window,
    base::dock::{Panel, PanelEvent},
    div,
    prelude::FluentBuilder,
    px,
};
use quay_core::RemotePath;
use quay_transfer::{Direction, State};
use quay_ui::{dock::PanelFace, prelude::*, progress::ProgressBar, scroll, tooltip::tooltip};

use crate::services::usual_download_folder;
use crate::session::Session;
use crate::state::AppState;

const MOST_TRANSFERS: usize = 3;

pub enum PlacesEvent {
    OpenRemote(RemotePath),
    OpenLocal(PathBuf),
    /// Bookmark the folder that is open.
    Bookmark,
    ShowTransfers,
}

/// Bookmarks on the server and on this computer, and the newest transfers.
pub struct PlacesPanel {
    state: AppState,
    session: Entity<Session>,
    /// The folder that is open in the active tab.
    current: RemotePath,
    focus: FocusHandle,
    _changes: [Subscription; 2],
}

impl EventEmitter<PanelEvent> for PlacesPanel {}
impl EventEmitter<PlacesEvent> for PlacesPanel {}

impl PlacesPanel {
    pub fn new(state: AppState, session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        Self {
            current: session.read(cx).home().clone(),
            focus: cx.focus_handle(),
            _changes: [
                cx.observe(&session, |_, _, cx| cx.notify()),
                cx.observe(&state.settings, |_, _, cx| cx.notify()),
            ],
            state,
            session,
        }
    }

    pub fn set_current(&mut self, current: RemotePath, cx: &mut Context<Self>) {
        if self.current != current {
            self.current = current;
            cx.notify();
        }
    }

    fn remove_remote(&mut self, bookmark: &RemotePath, cx: &mut Context<Self>) {
        let mut bookmarks = self.session.read(cx).profile().bookmarks.clone();
        bookmarks.retain(|other| other != bookmark);
        save_bookmarks(&self.state, &self.session, bookmarks, cx);
    }

    fn add_local(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choosing = self.state.services.picker.choose_folder("Choose a folder to bookmark");
        cx.spawn_in(window, async move |places, cx| {
            if let Some(folder) = choosing.await {
                let _ = places.update(cx, |places, cx| {
                    places.change_local(cx, |bookmarks| {
                        if !bookmarks.contains(&folder) {
                            bookmarks.push(folder);
                        }
                    });
                });
            }
        })
        .detach();
    }

    fn change_local(&self, cx: &mut Context<Self>, change: impl FnOnce(&mut Vec<PathBuf>)) {
        self.state.settings.update(cx, |settings, cx| {
            settings.change(|settings| change(&mut settings.local_bookmarks), cx);
        });
    }
}

pub fn save_bookmarks(state: &AppState, session: &Entity<Session>, bookmarks: Vec<RemotePath>, cx: &mut App) {
    let id = session.read(cx).profile().id;
    session.update(cx, |session, cx| session.set_bookmarks(bookmarks.clone(), cx));
    state.profiles.update(cx, |profiles, cx| {
        profiles.change(id, move |profile| profile.bookmarks = bookmarks.clone(), cx);
    });
}

/// Shortens the user's own folder to `~`.
fn short_path(path: &std::path::Path) -> String {
    let home = directories::UserDirs::new().map(|folders| folders.home_dir().to_owned());
    match home.and_then(|home| path.strip_prefix(home).ok().map(ToOwned::to_owned)) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~/{}", rest.display().to_string().replace('\\', "/")),
        None => path.display().to_string(),
    }
}

impl Focusable for PlacesPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for PlacesPanel {
    fn panel_name(&self) -> &'static str {
        "Places"
    }
}

impl PanelFace for PlacesPanel {
    fn title(&self, _: &App) -> SharedString {
        "Places".into()
    }

    fn mark(&self, _: &App) -> Option<Icon> {
        Some(Icon::Bookmark)
    }
}

impl Render for PlacesPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let session = self.session.read(cx);
        let home = session.home().clone();
        let bookmarks: Vec<_> = session
            .profile()
            .bookmarks
            .iter()
            .filter(|path| **path != home)
            .cloned()
            .collect();
        let add_remote = IconButton::new("add-remote", Icon::Plus, "Bookmark the open folder")
            .small()
            .on_click(cx.listener(|_, _, _, cx| cx.emit(PlacesEvent::Bookmark)));
        let add_local = IconButton::new("add-local", Icon::Plus, "Add a folder on this computer")
            .small()
            .on_click(cx.listener(|places, _, window, cx| places.add_local(window, cx)));
        let remote = std::iter::once((home, false)).chain(bookmarks.into_iter().map(|path| (path, true)));
        let remote: Vec<_> = remote
            .enumerate()
            .map(|(index, (path, can_remove))| self.remote_place(index, path, can_remove, window, cx))
            .collect();
        let settings = self.state.settings.read(cx).current();
        let usual = settings.download_folder.clone().or_else(usual_download_folder);
        let local = settings.local_bookmarks.clone();
        let local: Vec<_> = usual
            .map(|folder| (folder, false))
            .into_iter()
            .chain(local.into_iter().map(|folder| (folder, true)))
            .enumerate()
            .map(|(index, (folder, can_remove))| self.local_place(index, folder, can_remove, window, cx))
            .collect();
        let list = column()
            .id("place-list")
            .on_key_down(walk_with_arrows)
            .gap(px(2.))
            .p(px(10.))
            .child(section("Remote", add_remote))
            .children(remote)
            .child(div().h(px(12.)))
            .child(section("Local", add_local))
            .children(local);
        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(cx.colors().surface_0)
            .track_focus(&self.focus)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(scroll::vertical("places").size_full().child(list)),
            )
            .children(self.transfers(window, cx))
    }
}

fn section(name: &'static str, add: IconButton) -> Div {
    line()
        .h(px(26.))
        .px(px(6.))
        .justify_between()
        .child(caption(name))
        .child(add)
}

impl PlacesPanel {
    fn place(
        id: (&'static str, usize),
        text: String,
        mark: Icon,
        is_current: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<Div> {
        let colors = cx.colors();
        let ink = if is_current { colors.text_1 } else { colors.text_2 };
        div()
            .id(id)
            .keyboard_stop(id, window, cx)
            .flex()
            .w_full()
            .items_center()
            .gap(px(8.))
            .h(px(28.))
            .px(px(8.))
            .rounded(px(6.))
            .overflow_hidden()
            .cursor_pointer()
            .aria_label(text.clone())
            .tooltip(tooltip(text.clone()))
            .when(is_current, |place| place.bg(colors.accent_soft))
            .when(!is_current, |place| place.hover(|place| place.bg(colors.surface_1)))
            .selection_bar(is_current, cx)
            .child(
                icon(mark)
                    .size(13.)
                    .color(if is_current { colors.accent } else { colors.text_3 }),
            )
            .child(div().flex_1().min_w_0().child(code(text).truncate().color(ink)))
    }

    fn remote_place(
        &self,
        index: usize,
        path: RemotePath,
        can_remove: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let is_current = path == self.current;
        let mark = if can_remove { Icon::Server } else { Icon::Folder };
        let opened = path.clone();
        let place = Self::place(
            ("remote-place", index),
            path.as_str().to_owned(),
            mark,
            is_current,
            window,
            cx,
        )
        .on_click(cx.listener(move |_, _, _, cx| cx.emit(PlacesEvent::OpenRemote(opened.clone()))));
        let places = cx.entity();
        ContextMenu::new(("remote-menu", index), move |_, _| {
            let (places, path) = (places.clone(), path.clone());
            Menu::new().item(
                MenuItem::new("Remove bookmark")
                    .icon(Icon::Trash)
                    .disabled(!can_remove)
                    .on_select(move |_, _, cx| places.update(cx, |places, cx| places.remove_remote(&path, cx))),
            )
        })
        .w_full()
        .child(place)
    }

    fn local_place(
        &self,
        index: usize,
        folder: PathBuf,
        can_remove: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let opened = folder.clone();
        let place = Self::place(
            ("local-place", index),
            short_path(&folder),
            Icon::Device,
            false,
            window,
            cx,
        )
        .on_click(cx.listener(move |_, _, _, cx| cx.emit(PlacesEvent::OpenLocal(opened.clone()))));
        let places = cx.entity();
        ContextMenu::new(("local-menu", index), move |_, _| {
            let (places, folder) = (places.clone(), folder.clone());
            Menu::new().item(
                MenuItem::new("Remove bookmark")
                    .icon(Icon::Trash)
                    .disabled(!can_remove)
                    .on_select(move |_, _, cx| {
                        places.update(cx, |places, cx| {
                            places.change_local(cx, |bookmarks| bookmarks.retain(|other| *other != folder));
                        });
                    }),
            )
        })
        .w_full()
        .child(place)
    }

    fn transfers(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let colors = cx.colors();
        let session = self.session.read(cx);
        let transfers = session.transfers();
        if transfers.is_empty() {
            return None;
        }
        let active = session.active_transfers();
        let order = |state: &State| match state {
            State::Running | State::Asking => 0,
            State::Waiting | State::Paused => 1,
            _ => 2,
        };
        let mut shown: Vec<_> = transfers.iter().filter(|transfer| !transfer.is_folder).collect();
        shown.sort_by_key(|transfer| (order(&transfer.state), std::cmp::Reverse(transfer.id.number())));
        let rows = shown.into_iter().take(MOST_TRANSFERS).map(|transfer| {
            let mark = match transfer.direction {
                Direction::Upload => Icon::Up,
                Direction::Download => Icon::Down,
            };
            let failed = matches!(transfer.state, State::Failed(_));
            let share = format!("{:.0}%", transfer.progress() * 100.);
            let share = if failed { "failed".to_owned() } else { share };
            column()
                .gap(px(4.))
                .child(
                    line()
                        .gap(px(6.))
                        .child(icon(mark).size(10.).color(colors.text_3))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(code_small(transfer.name()).truncate().color(colors.text_2)),
                        )
                        .child(
                            code_small(share)
                                .size(10.)
                                .color(if failed { colors.danger } else { colors.text_3 }),
                        ),
                )
                .child(ProgressBar::new(transfer.progress()))
        });
        let rows = rows.collect::<Vec<_>>();
        let label = if active > 0 {
            format!("{active} active")
        } else {
            "done".to_owned()
        };
        let head = line()
            .justify_between()
            .child(caption("Transfers"))
            .child(caption(label).color(if active > 0 { colors.accent } else { colors.text_3 }));
        let list = div()
            .id("transfers-mini")
            .aria_label("Show transfers")
            .keyboard_stop("transfers-mini", window, cx)
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(10.))
            .p(px(14.))
            .line_above(cx)
            .cursor_pointer()
            .on_click(cx.listener(|_, _, _, cx| cx.emit(PlacesEvent::ShowTransfers)))
            .child(head)
            .children(rows);
        Some(list)
    }
}
