use gpui_kit::{
    App, Context, DismissEvent, Div, EventEmitter, IntoElement, ParentElement, Render, Styled, Subscription, Window,
    div, prelude::FluentBuilder, px,
};
use quay_storage::Settings;
use quay_ui::{layout::Notice, prelude::*, progress::ProgressBar, scroll, select::Select, toggle::Switch};

use crate::commands::{self, Place};
use crate::services::usual_download_folder;
use crate::state::{AppState, UpdateStep, Updates};
use crate::window_frame;

const WIDTH: f32 = 620.;
const HEIGHT: f32 = 480.;
/// The dialog's header and tabs, and room around it.
const AROUND: f32 = 330.;
const CODE_SIZES: [u16; 9] = [10, 11, 12, 13, 14, 15, 16, 18, 20];
const TRANSFER_COUNTS: [usize; 6] = [1, 2, 3, 4, 6, 8];
const FRAME_HINT: &str = if window_frame::CHANGES_WHILE_OPEN {
    "Your system draws the title bar and window buttons"
} else {
    "Your system draws the title bar and window buttons. Changes the next time you open Quay"
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    General,
    Shortcuts,
    Updates,
}

/// The settings, the list of shortcuts and the updates.
pub struct SettingsDialog {
    state: AppState,
    page: Page,
    _changes: [Subscription; 2],
}

impl EventEmitter<DismissEvent> for SettingsDialog {}

impl SettingsDialog {
    pub fn new(state: AppState, page: Page, cx: &mut Context<Self>) -> Self {
        Self {
            page,
            _changes: [
                cx.observe(&state.settings, |_, _, cx| cx.notify()),
                cx.observe(&state.updates, |_, _, cx| cx.notify()),
            ],
            state,
        }
    }

    fn change(&self, change: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        self.state
            .settings
            .update(cx, |settings, cx| settings.change(change, cx));
    }

    fn switch(
        &self,
        id: &'static str,
        title: &'static str,
        hint: &'static str,
        read: fn(&mut Settings) -> &mut bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut settings = self.state.settings.read(cx).current().clone();
        let switch = Switch::new(id, *read(&mut settings))
            .accessible_label(title)
            .on_change(cx.listener(move |dialog, on: &bool, _, cx| {
                dialog.change(|settings| *read(settings) = *on, cx);
            }));
        row(title, hint, switch, cx)
    }

    fn choose_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choosing = self.state.services.picker.choose_folder("Choose where downloads go");
        cx.spawn_in(window, async move |dialog, cx| {
            if let Some(folder) = choosing.await {
                let _ = dialog.update(cx, |dialog, cx| {
                    dialog.change(|settings| settings.download_folder = Some(folder), cx);
                });
            }
        })
        .detach();
    }

    fn general(&self, cx: &mut Context<Self>) -> Div {
        let settings = self.state.settings.read(cx).current().clone();
        let folder = settings.download_folder.clone().or_else(usual_download_folder);
        let folder = folder.map(|folder| folder.display().to_string()).unwrap_or_default();
        let has_own_folder = settings.download_folder.is_some();
        let folders = line()
            .child(
                Button::new("download-folder", "Choose")
                    .icon(Icon::FolderOpen)
                    .on_click(cx.listener(|dialog, _, window, cx| dialog.choose_folder(window, cx))),
            )
            .when(has_own_folder, |buttons| {
                buttons.child(
                    IconButton::new("usual-folder", Icon::Close, "Use the system's download folder").on_click(
                        cx.listener(|dialog, _, _, cx| {
                            dialog.change(|settings| settings.download_folder = None, cx);
                        }),
                    ),
                )
            });
        let sizes = with_current(&CODE_SIZES, settings.code_font_size);
        let shown = sizes.iter().position(|size| *size == settings.code_font_size);
        let labels: Vec<_> = sizes.iter().map(|size| format!("{size} px")).collect();
        let size = Select::new("code-size", "Code size", shown)
            .options(labels)
            .width(px(110.))
            .on_select(cx.listener(move |dialog, index: &usize, _, cx| {
                let size = sizes[*index];
                dialog.change(|settings| settings.code_font_size = size, cx);
            }));
        let counts = with_current(&TRANSFER_COUNTS, settings.transfers_at_once);
        let shown = counts.iter().position(|count| *count == settings.transfers_at_once);
        let labels: Vec<_> = counts.iter().map(ToString::to_string).collect();
        let at_once = Select::new("transfers-at-once", "Transfers at the same time", shown)
            .options(labels)
            .width(px(110.))
            .on_select(cx.listener(move |dialog, index: &usize, _, cx| {
                let count = counts[*index];
                dialog.change(|settings| settings.transfers_at_once = count, cx);
            }));
        column()
            .gap(px(0.))
            .child(section("Files"))
            .child(self.switch(
                "hidden-files",
                "Show hidden files",
                "Names that start with a dot",
                |settings| &mut settings.show_hidden_files,
                cx,
            ))
            .child(self.switch(
                "confirm-deletion",
                "Ask before deleting",
                "Files on a server have no recycle bin",
                |settings| &mut settings.confirm_deletion,
                cx,
            ))
            .child(section("Transfers"))
            .child(row("Download folder", folder, folders, cx))
            .child(row(
                "Transfers at the same time",
                "Each one uses its own connection",
                at_once,
                cx,
            ))
            .child(section("Appearance"))
            .child(row("Code size", "For the editor and the terminal", size, cx))
            .child(self.switch(
                "reduce-motion",
                "Reduce motion",
                "Turns off animations",
                |settings| &mut settings.reduce_motion,
                cx,
            ))
            .child(self.switch(
                "system-frame",
                "Use the system window frame",
                FRAME_HINT,
                |settings| &mut settings.system_window_frame,
                cx,
            ))
    }

    fn shortcuts(&self, cx: &mut Context<Self>) -> Div {
        let rows = commands::all().into_iter().filter_map(|command| {
            let keys = command.shortcut_text()?;
            let place = match command.place {
                Place::Files => "In the list of files",
                Place::Workspace => "While connected",
                Place::Anywhere => "Everywhere",
            };
            let keys = Chip::new(keys);
            Some(row(command.title, place, keys, cx))
        });
        column().gap(px(0.)).children(rows.collect::<Vec<_>>())
    }

    fn updates(&self, cx: &mut Context<Self>) -> Div {
        let updates = self.state.updates.read(cx);
        let colors = cx.colors();
        let current = updates.current().to_string();
        let newest = updates
            .available()
            .map(|release| (release.version.to_string(), release.notes.clone()));
        let step = updates.step();
        let (status, progress) = match (&step, &newest) {
            (UpdateStep::Installing(share), _) => ("Downloading the update".to_owned(), Some(*share)),
            (UpdateStep::ReadyToRestart, _) => ("The update is ready. Restart to finish it.".to_owned(), None),
            (UpdateStep::Available, Some((version, _))) => (format!("Version {version} is available"), None),
            _ if updates.is_checking() => ("Looking for updates".to_owned(), None),
            _ => ("No newer version is known".to_owned(), None),
        };
        let action = match step {
            UpdateStep::Available if updates.can_install() => Some("Install"),
            UpdateStep::Available => Some("Open the download page"),
            UpdateStep::ReadyToRestart => Some("Restart now"),
            _ => None,
        };
        let can_check = !updates.is_checking() && !matches!(step, UpdateStep::Installing(_));
        let problem = updates.list_error().map(str::to_owned);
        let checking = self.state.updates.clone();
        let check = Button::new("check-now", "Check now")
            .icon(Icon::Refresh)
            .disabled(!can_check)
            .on_click(move |_, _, cx| checking.update(cx, Updates::check));
        let installing = self.state.updates.clone();
        let install = action.map(|label| {
            Button::new("install-update", label)
                .primary()
                .on_click(move |_, _, cx| installing.update(cx, Updates::install))
        });
        let notes = newest.map(|(_, notes)| notes).filter(|notes| !notes.trim().is_empty());
        column()
            .gap(px(14.))
            .child(
                line()
                    .justify_between()
                    .child(
                        column()
                            .gap(px(2.))
                            .child(strong(status))
                            .child(note(format!("You have version {current}")).color(colors.text_3)),
                    )
                    .child(line().flex_none().child(check).children(install)),
            )
            .children(progress.map(ProgressBar::new))
            .children(problem.map(Notice::warning))
            .children(notes.map(|notes| {
                column()
                    .gap(px(6.))
                    .child(caption("What is new"))
                    .child(body(notes).wrap().color(colors.text_2))
            }))
            .child(self.switch(
                "check-regularly",
                "Check for updates regularly",
                "Asks GitHub for the list of releases, a few times a day",
                |settings| &mut settings.check_for_updates,
                cx,
            ))
    }
}

fn with_current<T: Copy + Ord>(choices: &[T], current: T) -> Vec<T> {
    let mut choices = choices.to_vec();
    if !choices.contains(&current) {
        choices.push(current);
        choices.sort_unstable();
    }
    choices
}

fn section(name: &'static str) -> Div {
    div().pt(px(14.)).pb(px(4.)).child(caption(name))
}

fn row(title: &'static str, hint: impl Into<String>, control: impl IntoElement, cx: &App) -> Div {
    line()
        .justify_between()
        .gap(px(16.))
        .py(px(9.))
        .line_below(cx)
        .child(
            column()
                .flex_1()
                .gap(px(1.))
                .child(body(title))
                .child(note(hint.into()).truncate().color(cx.colors().text_3)),
        )
        .child(div().flex_none().child(control))
}

impl Render for SettingsDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pages = [
            ("page-general", "General", Icon::Settings, Page::General),
            ("page-shortcuts", "Shortcuts", Icon::List, Page::Shortcuts),
            ("page-updates", "Updates", Icon::Download, Page::Updates),
        ];
        let pages = pages.map(|(id, name, mark, page)| {
            Button::new(id, name)
                .icon(mark)
                .ghost()
                .selected(self.page == page)
                .on_click(cx.listener(move |dialog, _, _, cx| {
                    dialog.page = page;
                    cx.notify();
                }))
        });
        let (name, content) = match self.page {
            Page::General => ("settings-general", self.general(cx)),
            Page::Shortcuts => ("settings-shortcuts", self.shortcuts(cx)),
            Page::Updates => ("settings-updates", self.updates(cx)),
        };
        let height = px(HEIGHT).min(window.viewport_size().height - px(AROUND));
        Dialog::new("settings", "Settings")
            .width(WIDTH)
            .on_close(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)))
            .child(line().flex_none().px(px(14.)).py(px(8.)).line_below(cx).children(pages))
            .child(
                div().h(height).child(
                    scroll::vertical(name)
                        .size_full()
                        .child(div().px(px(18.)).py(px(8.)).child(content)),
                ),
            )
    }
}
