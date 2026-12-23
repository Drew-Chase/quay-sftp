mod title_bar;

use gpui_kit::{
    App, AppContext, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement, ParentElement,
    Render, Styled, Subscription, Window, div,
};
use quay_core::{Profile, Secret};
use quay_ui::{
    frame,
    toast::{self, Toast},
};

use crate::commands::{CheckForUpdates, Disconnect, ImportSshConfig, OpenPalette, OpenSettings, Quit};
use crate::format;
use crate::overlay;
use crate::screens::attempt::{Attempt, AttemptEvent, Connected};
use crate::screens::dialogs::{ConfirmDialog, import_ssh_config};
use crate::screens::palette::{Palette, PaletteEvent};
use crate::screens::settings::{Page, SettingsDialog};
use crate::screens::start::{StartEvent, StartScreen};
use crate::screens::workspace::{Workspace, WorkspaceEvent, with_commands};
use crate::session::Session;
use crate::state::{AppState, Updates, UpdatesEvent};
use crate::window_frame::{self, WindowFrame};
use crate::window_placement::WindowKeeper;

const APP_NAME: &str = "Quay";

/// What ends when the user leaves a server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Leaving {
    Server,
    App,
    AppToUpdate,
}

/// The window: the start screen or the open server, under one title bar.
pub struct Shell {
    state: AppState,
    start: Entity<StartScreen>,
    workspace: Option<Entity<Workspace>>,
    attempt_events: Option<Subscription>,
    workspace_events: Vec<Subscription>,
    palette_events: Option<Subscription>,
    focus: FocusHandle,
    may_drag_window: bool,
    window_frame: WindowFrame,
    _window_keeper: Entity<WindowKeeper>,
    _subscriptions: Vec<Subscription>,
}

impl Shell {
    pub fn new(state: AppState, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let start = cx.new(|cx| StartScreen::new(state.clone(), window, cx));
        let subscriptions = vec![
            cx.subscribe_in(&start, window, |shell, _, event, window, cx| {
                let StartEvent::Connect {
                    profile,
                    secret,
                    remember,
                } = event;
                shell.connect((**profile).clone(), secret.clone(), *remember, window, cx);
            }),
            cx.subscribe_in(&state.updates, window, |shell, _, event, window, cx| match event {
                UpdatesEvent::ReadyToRestart => shell.leave(Leaving::AppToUpdate, window, cx),
                UpdatesEvent::Failed(message) => toast::show(Toast::error(message.clone()), cx),
            }),
            cx.observe_in(&state.settings, window, |shell, settings, window, cx| {
                let settings = settings.read(cx).current();
                let (uses_system, at_once) = (settings.system_window_frame, settings.transfers_at_once);
                if shell.window_frame.change(uses_system) {
                    window.request_decorations(window_frame::wanted_decorations(uses_system));
                }
                if let Some(workspace) = &shell.workspace {
                    let session = workspace.read(cx).session().read(cx);
                    session.queue().set_at_once(at_once);
                }
                cx.notify();
            }),
            cx.on_focus_lost(window, |shell, window, cx| {
                if !overlay::is_open(cx) {
                    shell.return_focus(window, cx);
                }
            }),
        ];
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            let _ = weak.update(cx, |shell, cx| shell.leave(Leaving::App, window, cx));
            false
        });
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let uses_system = state.settings.read(cx).current().system_window_frame;
        let shell = Self {
            _window_keeper: cx.new(|cx| WindowKeeper::new(state.clone(), window, cx)),
            state,
            start,
            workspace: None,
            attempt_events: None,
            workspace_events: Vec::new(),
            palette_events: None,
            focus,
            may_drag_window: false,
            window_frame: WindowFrame::of_new_window(uses_system),
            _subscriptions: subscriptions,
        };
        shell.find_supported_buttons(cx);
        shell
    }

    fn find_supported_buttons(&self, cx: &mut Context<Self>) {
        let Some(finding) = window_frame::ask_window_manager(cx) else {
            return;
        };
        cx.spawn(async move |shell, cx| {
            if let Some(supported) = finding.await {
                let _ = shell.update(cx, |shell, cx| {
                    shell.window_frame.set_supported(supported);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn return_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.workspace {
            Some(workspace) => workspace.update(cx, |workspace, cx| workspace.focus_files(window, cx)),
            None => self.focus.focus(window, cx),
        }
    }

    fn connect(
        &mut self,
        profile: Profile,
        secret: Option<Secret>,
        remember: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = self.state.clone();
        let attempt = cx.new(|cx| Attempt::new(state, profile, secret, remember, window, cx));
        self.attempt_events = Some(
            cx.subscribe_in(&attempt, window, |shell, _, event, window, cx| match event {
                AttemptEvent::Connected(connected) => shell.connected(connected, window, cx),
                AttemptEvent::Edit(profile) => {
                    // While connected the start screen isn't there to edit on.
                    if shell.workspace.is_none() {
                        shell.start.update(cx, |start, cx| start.edit(profile, window, cx));
                    }
                }
            }),
        );
        overlay::show(attempt, cx);
    }

    fn reconnect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(workspace) = &self.workspace else { return };
        let session = workspace.read(cx).session().read(cx);
        let (profile, secret) = (session.profile().clone(), session.credentials().secret.clone());
        self.connect(profile, secret, false, window, cx);
    }

    fn connected(&mut self, connected: &Connected, window: &mut Window, cx: &mut Context<Self>) {
        let Connected {
            profile,
            credentials,
            connection,
            home,
        } = connected.clone();
        if let Some(workspace) = &self.workspace {
            let session = workspace.read(cx).session().clone();
            session.update(cx, |session, cx| session.reconnected(connection, cx));
            return;
        }
        let services = self.state.services.clone();
        let at_once = self.state.settings.read(cx).current().transfers_at_once;
        window.set_window_title(&format!("{} - {APP_NAME}", profile.title()));
        let session = cx.new(|cx| Session::new(services, profile, credentials, connection, home, at_once, cx));
        let workspace = cx.new(|cx| Workspace::new(self.state.clone(), session, window, cx));
        self.workspace_events = vec![
            cx.observe(&workspace, |_, _, cx| cx.notify()),
            cx.subscribe_in(&workspace, window, |shell, _, event, window, cx| match event {
                WorkspaceEvent::Reconnect => shell.reconnect(window, cx),
            }),
        ];
        self.workspace = Some(workspace);
        cx.notify();
    }

    /// Asks first when files have unsaved changes or transfers are not finished.
    fn leave(&mut self, leaving: Leaving, window: &mut Window, cx: &mut Context<Self>) {
        let Some(question) = self.reason_to_stay(leaving, cx) else {
            return self.leave_now(leaving, window, cx);
        };
        let shell = cx.weak_entity();
        question
            .danger()
            .on_confirm(move |window, cx| {
                let _ = shell.update(cx, |shell, cx| shell.leave_now(leaving, window, cx));
            })
            .open(window, cx);
    }

    fn reason_to_stay(&self, leaving: Leaving, cx: &App) -> Option<ConfirmDialog> {
        let workspace = self.workspace.as_ref()?.read(cx);
        let unsaved = workspace.unsaved(cx);
        let transfers = workspace.session().read(cx).active_transfers();
        let mut reasons = Vec::new();
        if !unsaved.is_empty() {
            reasons.push(format!(
                "Changes to {} are not saved and would be lost.",
                unsaved.join(", ")
            ));
        }
        if transfers > 0 {
            let count = format::count(transfers, "transfer");
            reasons.push(format!("{count} would stop before the end."));
        }
        let (title, action) = match leaving {
            Leaving::Server => ("Disconnect now?", "Disconnect"),
            Leaving::App => ("Quit now?", "Quit"),
            Leaving::AppToUpdate => ("Restart now?", "Restart"),
        };
        (!reasons.is_empty()).then(|| ConfirmDialog::new(title, reasons.join(" "), action))
    }

    fn leave_now(&mut self, leaving: Leaving, window: &mut Window, cx: &mut Context<Self>) {
        match leaving {
            Leaving::Server => {
                overlay::close_all(cx);
                self.attempt_events = None;
                self.workspace_events.clear();
                if let Some(workspace) = self.workspace.take() {
                    workspace.update(cx, |workspace, cx| workspace.save_now(cx));
                }
                window.set_window_title(APP_NAME);
                self.focus.focus(window, cx);
                cx.notify();
            }
            Leaving::App => cx.quit(),
            Leaving::AppToUpdate => {
                self.state.updates.update(cx, |updates, _| updates.restart_on_quit());
                cx.quit();
            }
        }
    }

    fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if overlay::is_open(cx) {
            return;
        }
        let folders = self.workspace.as_ref().map(|workspace| {
            let session = workspace.read(cx).session().read(cx);
            let mut folders = vec![session.home().clone()];
            folders.extend(
                session
                    .profile()
                    .bookmarks
                    .iter()
                    .filter(|path| *path != session.home())
                    .cloned(),
            );
            folders
        });
        let profiles = self.state.profiles.read(cx).all().to_vec();
        let palette = cx.new(|cx| Palette::new(folders, &profiles, window, cx));
        self.palette_events = Some(
            cx.subscribe_in(&palette, window, |shell, _, event, window, cx| match event {
                PaletteEvent::Folder(path) => {
                    if let Some(workspace) = &shell.workspace {
                        workspace.update(cx, |workspace, cx| workspace.go_to(path.clone(), window, cx));
                    }
                }
                PaletteEvent::Connection(id) => {
                    if let Some(profile) = shell.state.profiles.read(cx).find(*id).cloned() {
                        shell.connect(profile, None, true, window, cx);
                    }
                }
            }),
        );
        overlay::show(palette, cx);
    }

    fn open_settings(&self, page: Page, cx: &mut Context<Self>) {
        if !overlay::is_open(cx) {
            let dialog = cx.new(|cx| SettingsDialog::new(self.state.clone(), page, cx));
            overlay::show(dialog, cx);
        }
    }

    fn with_commands(&self, root: Div, cx: &mut Context<Self>) -> Div {
        let root = root
            .on_action(cx.listener(|shell, _: &Quit, window, cx| shell.leave(Leaving::App, window, cx)))
            .on_action(cx.listener(|shell, _: &OpenPalette, window, cx| shell.open_palette(window, cx)))
            .on_action(cx.listener(|shell, _: &OpenSettings, _, cx| shell.open_settings(Page::General, cx)))
            .on_action(cx.listener(|shell, _: &ImportSshConfig, window, cx| {
                import_ssh_config(shell.state.clone(), window, cx);
            }))
            .on_action(cx.listener(|shell, _: &CheckForUpdates, _, cx| {
                shell.open_settings(Page::Updates, cx);
                shell.state.updates.update(cx, Updates::check);
            }));
        match &self.workspace {
            Some(workspace) => {
                with_commands(root, workspace).on_action(cx.listener(|shell, _: &Disconnect, window, cx| {
                    if !overlay::is_open(cx) {
                        shell.leave(Leaving::Server, window, cx);
                    }
                }))
            }
            None => root,
        }
    }
}

impl Focusable for Shell {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let space = div().flex_1().min_w_0().min_h_0();
        // The start screen reaches to the top of the window, behind the title bar.
        let (behind, below) = match &self.workspace {
            Some(workspace) => (None, space.child(workspace.clone())),
            None => (Some(div().absolute().inset_0().child(self.start.clone())), space),
        };
        let root = frame::root(cx).track_focus(&self.focus);
        self.with_commands(root, cx)
            .children(behind)
            .child(self.title_bar(window, cx))
            .child(below)
            .child(overlay::layer(cx))
            .child(toast::layer(cx))
    }
}

#[cfg(test)]
#[path = "../../tests/screens/shell.rs"]
mod tests;
