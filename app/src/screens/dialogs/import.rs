use std::io::ErrorKind;
use std::path::PathBuf;

use gpui_kit::{
    App, AppContext, Context, DismissEvent, EventEmitter, IntoElement, ParentElement, Render, SharedString, Styled,
    Window, div, prelude::FluentBuilder, px,
};
use quay_core::{Profile, Protocol};
use quay_sftp::{ConfiguredServer, Reader, read_ssh_config};
use quay_ui::{
    prelude::*,
    scroll,
    toast::{self, Toast},
    toggle::Checkbox,
};

use super::ConfirmDialog;
use crate::format;
use crate::overlay;
use crate::state::AppState;

const ROW: f32 = 52.;
const HEIGHT: f32 = 420.;
/// The dialog's header, text and buttons, and room around it.
const AROUND: f32 = 340.;

/// Offers the servers of the user's own SSH config.
pub fn import_ssh_config(state: AppState, window: &mut Window, cx: &mut App) {
    let Some(folders) = directories::UserDirs::new() else {
        toast::show(Toast::error("Your home folder could not be found"), cx);
        return;
    };
    let reader = Reader {
        home: folders.home_dir().to_owned(),
        user: std::env::var("USERNAME")
            .or_else(|_| std::env::var("USER"))
            .unwrap_or_default(),
    };
    import_from(state, reader.home.join(".ssh").join("config"), reader, window, cx);
}

fn import_from(state: AppState, file: PathBuf, reader: Reader, window: &mut Window, cx: &mut App) {
    let (path, whose) = (file.clone(), reader.clone());
    let reading = cx.background_spawn(async move { read_ssh_config(&path, &whose) });
    window
        .spawn(cx, async move |cx| {
            let outcome = reading.await;
            let _ = cx.update(|window, cx| match outcome {
                Ok(servers) if servers.is_empty() => {
                    let message = format!("{} names no servers", file.display());
                    toast::show(Toast::info(message), cx);
                }
                Ok(servers) => ImportDialog::open(state, servers, reader, cx),
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    ConfirmDialog::new(
                        "No SSH config found",
                        format!("There is no file at {}.", file.display()),
                        "Choose a file",
                    )
                    .on_confirm(move |window, cx| choose_file(state.clone(), reader.clone(), window, cx))
                    .open(window, cx);
                }
                Err(error) => {
                    let message = format!("{} could not be read: {error}", file.display());
                    toast::show(Toast::error(message), cx);
                }
            });
        })
        .detach();
}

fn choose_file(state: AppState, reader: Reader, window: &mut Window, cx: &mut App) {
    let choosing = state.services.picker.choose_ssh_config();
    window
        .spawn(cx, async move |cx| {
            if let Some(file) = choosing.await {
                let _ = cx.update(|window, cx| import_from(state, file, reader, window, cx));
            }
        })
        .detach();
}

struct Offer {
    profile: Profile,
    is_chosen: bool,
    /// Why it can't be imported.
    obstacle: Option<&'static str>,
}

impl Offer {
    fn new(server: ConfiguredServer, saved: &[Profile]) -> Self {
        let profile = server.profile;
        let is_saved = saved.iter().any(|other| {
            other.protocol == Protocol::Sftp
                && other.host.eq_ignore_ascii_case(&profile.host)
                && other.port == profile.port
                && other.user == profile.user
        });
        let obstacle = match (is_saved, server.needs_jump) {
            (true, _) => Some("Already saved"),
            (_, true) => Some("Needs a jump host"),
            _ => None,
        };
        Self {
            // Git servers have an SSH user of that name, but no files to browse.
            is_chosen: obstacle.is_none() && profile.user != "git",
            obstacle,
            profile,
        }
    }
}

/// The servers of an SSH config, to pick the ones to save.
struct ImportDialog {
    state: AppState,
    reader: Reader,
    offers: Vec<Offer>,
}

impl EventEmitter<DismissEvent> for ImportDialog {}

impl ImportDialog {
    fn open(state: AppState, servers: Vec<ConfiguredServer>, reader: Reader, cx: &mut App) {
        let saved = state.profiles.read(cx).all();
        let offers = servers.into_iter().map(|server| Offer::new(server, saved)).collect();
        let dialog = cx.new(|_| Self { state, reader, offers });
        overlay::show(dialog, cx);
    }

    fn chosen(&self) -> usize {
        self.offers.iter().filter(|offer| offer.is_chosen).count()
    }

    fn choose_all(&mut self, on: bool, cx: &mut Context<Self>) {
        for offer in self.offers.iter_mut().filter(|offer| offer.obstacle.is_none()) {
            offer.is_chosen = on;
        }
        cx.notify();
    }

    fn import(&mut self, cx: &mut Context<Self>) {
        let count = self.chosen();
        let chosen = self.offers.iter().filter(|offer| offer.is_chosen);
        self.state.profiles.update(cx, |profiles, cx| {
            for offer in chosen {
                profiles.save(offer.profile.clone(), cx);
            }
        });
        let message = format!("{} imported", format::count(count, "connection"));
        toast::show(Toast::success(message), cx);
        cx.emit(DismissEvent);
    }

    fn row(&self, index: usize, offer: &Offer, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = cx.colors();
        let choose = cx.listener(move |dialog: &mut Self, on: &bool, _, cx| {
            dialog.offers[index].is_chosen = *on;
            cx.notify();
        });
        let title = SharedString::from(offer.profile.title().to_owned());
        line()
            .flex_none()
            .h(px(ROW))
            .gap(px(12.))
            .px(px(18.))
            .child(
                Checkbox::new(("server", index), offer.is_chosen)
                    .accessible_label(title.clone())
                    .disabled(offer.obstacle.is_some())
                    .on_change(choose),
            )
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .gap(px(1.))
                    .child(strong(title).truncate())
                    .child(code_small(offer.profile.address()).truncate().color(colors.text_2)),
            )
            .children(offer.obstacle.map(|text| body(text).size(12.).color(colors.text_3)))
            .when(offer.obstacle.is_some(), |row| row.opacity(0.7))
    }
}

impl Render for ImportDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chosen = self.chosen();
        let free = self.offers.iter().filter(|offer| offer.obstacle.is_none()).count();
        let rows: Vec<_> = self
            .offers
            .iter()
            .enumerate()
            .map(|(index, offer)| self.row(index, offer, cx))
            .collect();
        let height = (rows.len() as f32 * ROW).min(HEIGHT);
        let height = px(height).min((window.viewport_size().height - px(AROUND)).max(px(ROW * 2.)));
        let all = Checkbox::new("all-servers", chosen == free && free > 0)
            .label("Choose all")
            .disabled(free == 0)
            .on_change(cx.listener(|dialog, on: &bool, _, cx| dialog.choose_all(*on, cx)));
        let other = Button::new("other-file", "Other file")
            .ghost()
            .on_click(cx.listener(|dialog, _, window, cx| {
                cx.emit(DismissEvent);
                let (state, reader) = (dialog.state.clone(), dialog.reader.clone());
                window.defer(cx, move |window, cx| choose_file(state, reader, window, cx));
            }));
        let action = match chosen {
            0 => "Import".to_owned(),
            _ => format!("Import {chosen}"),
        };
        Dialog::new("import", "Import from SSH config")
            .width(520.)
            .on_close(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)))
            .child(line().flex_none().px(px(18.)).py(px(12.)).line_below(cx).child(all))
            .child(
                div().h(height).child(
                    scroll::vertical("servers")
                        .size_full()
                        .child(div().flex().flex_col().children(rows)),
                ),
            )
            .footer(other)
            .footer(spacer())
            .footer(Button::new("cancel", "Cancel").on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))))
            .footer(
                Button::new("confirm", action)
                    .primary()
                    .disabled(chosen == 0)
                    .on_click(cx.listener(|dialog, _, _, cx| dialog.import(cx))),
            )
    }
}

#[cfg(test)]
#[path = "../../../tests/screens/dialogs/import.rs"]
mod tests;
