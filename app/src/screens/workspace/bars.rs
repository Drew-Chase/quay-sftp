use gpui_kit::{
    Action, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};
use quay_transfer::State;
use quay_ui::{frame, prelude::*, tooltip::tooltip};

use super::Workspace;
use super::arrangement::Slot;
use super::dock::preset_items;
use crate::commands::{self, *};
use crate::format;
use crate::screens::tag_color;

const WIDE_WINDOW: f32 = 1080.;

fn button(id: &'static str, mark: Icon, label: &str, action: impl Action) -> IconButton {
    let label = match commands::shortcut_text(&action) {
        Some(keys) => format!("{label} ({keys})"),
        None => label.to_owned(),
    };
    IconButton::new(id, mark, label).on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
}

impl Workspace {
    /// The part of the title bar about this server.
    pub fn title_content(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let is_wide = window.viewport_size().width >= px(WIDE_WINDOW);
        let files = self.active_files();
        let files = files.as_ref().map(|files| files.read(cx));
        let can_go_back = files.is_some_and(|files| files.can_go_back());
        let can_go_forward = files.is_some_and(|files| files.can_go_forward());
        let can_go_up = files.is_some_and(|files| !files.path().is_root());
        let active = self.session.read(cx).active_transfers();
        let badge = (active > 0).then(|| Chip::new(active.to_string()).color(cx.colors().accent));
        let has_terminal = self.arrangement.slots().any(|slot| matches!(slot, Slot::Terminal(_)));
        line()
            .flex_1()
            .h_full()
            .gap(px(10.))
            .child(self.server(is_wide, cx))
            .child(
                line()
                    .flex_none()
                    .gap(px(2.))
                    .child(button("back", Icon::Back, "Back", GoBack).disabled(!can_go_back))
                    .child(button("forward", Icon::ChevronRight, "Forward", GoForward).disabled(!can_go_forward))
                    .child(button("up", Icon::Up, "Up one folder", GoUp).disabled(!can_go_up)),
            )
            .child(div().flex_1().min_w_0().child(self.address.clone()))
            .child(
                line()
                    .flex_none()
                    .gap(px(2.))
                    .child(button("search", Icon::Search, "Search", OpenPalette))
                    .child(
                        MenuButton::icon("layouts", Icon::Panels, "Panels and layouts")
                            .align_right()
                            .menu(self.panel_items().append(preset_items(&cx.weak_entity()))),
                    )
                    .child(button("terminal", Icon::Terminal, "Terminal", ToggleTerminal).selected(has_terminal))
                    .child(
                        button("transfers", Icon::Transfers, "Transfers", ToggleTransfers)
                            .selected(self.is_shown(Slot::Transfers)),
                    )
                    .children(badge)
                    .child(button("settings", Icon::Settings, "Settings", OpenSettings)),
            )
    }

    fn panel_items(&self) -> Menu {
        let item = |label: &'static str, is_shown: bool, action: Box<dyn Action>| {
            let keys = commands::shortcut_text(action.as_ref());
            let item = MenuItem::new(label)
                .checked(is_shown)
                .on_select(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx));
            match keys {
                Some(keys) => item.shortcut(keys),
                None => item,
            }
        };
        let has_terminal = self.arrangement.slots().any(|slot| matches!(slot, Slot::Terminal(_)));
        Menu::new()
            .heading("Panels")
            .item(item("Places", self.is_shown(Slot::Places), Box::new(TogglePlaces)))
            .item(item(
                "Local files",
                self.is_shown(Slot::Local),
                Box::new(ToggleLocalFiles),
            ))
            .item(item("Terminal", has_terminal, Box::new(ToggleTerminal)))
            .item(item(
                "Transfers",
                self.is_shown(Slot::Transfers),
                Box::new(ToggleTransfers),
            ))
            .separator()
    }

    fn server(&self, is_wide: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let session = self.session.read(cx);
        let profile = session.profile();
        let colors = cx.colors();
        let ink = if session.is_lost() { colors.danger } else { colors.ok };
        let address = profile.address();
        let menu = {
            let address = address.clone();
            Menu::new()
                .item(
                    MenuItem::new("Copy address")
                        .icon(Icon::Copy)
                        .on_select(move |_, _, cx| {
                            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(address.clone()));
                        }),
                )
                .separator()
                .item(
                    MenuItem::new("Disconnect")
                        .icon(Icon::LogOut)
                        .on_select(|_, window, cx| window.dispatch_action(Box::new(Disconnect), cx)),
                )
        };
        let content = line()
            .gap(px(8.))
            .child(StatusDot::new(ink))
            .child(
                div()
                    .max_w(px(180.))
                    .child(strong(profile.title().to_owned()).truncate()),
            )
            .children(profile.tag.map(|tag| Chip::new(tag.name()).color(tag_color(tag, cx))))
            .when(is_wide && profile.title() != address, |server| {
                let address = code_small(address.clone()).truncate().color(colors.text_3);
                server.child(div().max_w(px(260.)).child(address))
            });
        MenuButton::field("server", format!("Connected to {address}"), content).menu(menu)
    }

    pub(super) fn status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let session = self.session.read(cx);
        let profile = session.profile();
        let colors = cx.colors();
        let quiet = |text: String| code_small(text).color(colors.text_3);
        let (state, ink) = match session.is_lost() {
            true => ("Connection lost", colors.danger),
            false => ("Connected", colors.ok),
        };
        let files = self.active_files();
        let files = files.as_ref().map(|files| files.read(cx));
        let folder = files.map(|files| quiet(format!("cwd: {}", files.path())).truncate());
        let count = files.map(|files| quiet(format::count(files.listing().rows().len(), "item")));
        let active = session.active_transfers();
        let speed: u64 = session
            .transfers()
            .iter()
            .filter(|transfer| transfer.state == State::Running)
            .map(|transfer| transfer.bytes_per_second)
            .sum();
        let transfers = (active > 0).then(|| {
            let mut text = format::count(active, "transfer");
            if speed > 0 {
                text = format!("{text} · {}/s", format::size(speed));
            }
            line()
                .id("transfer-status")
                .flex_none()
                .gap(px(5.))
                .cursor_pointer()
                .on_click(|_, window, cx| window.dispatch_action(Box::new(ToggleTransfers), cx))
                .child(icon(Icon::Transfers).size(10.).color(colors.accent))
                .child(quiet(text))
        });
        let unencrypted = (!profile.protocol.is_encrypted()).then(|| {
            line()
                .id("unencrypted")
                .flex_none()
                .gap(px(5.))
                .tooltip(tooltip("Passwords and files cross the network in plain text."))
                .child(icon(Icon::Unlocked).size(10.).color(colors.warn))
                .child(code_small("unencrypted").color(colors.warn))
        });
        frame::status_bar(cx)
            .child(
                line()
                    .flex_none()
                    .gap(px(6.))
                    .child(StatusDot::new(ink))
                    .child(quiet(format!("{state} · {}", profile.protocol.name().to_lowercase()))),
            )
            .children(unencrypted)
            .child(quiet(format!("{}@{}", profile.user, profile.host)).truncate())
            .children(folder)
            .child(spacer())
            .children(transfers)
            .children(count.map(|count| div().flex_none().child(count)))
    }
}
