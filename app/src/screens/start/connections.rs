use gpui_kit::{
    App, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Subscription, Window,
    component::input::{InputEvent, InputState},
    div, linear_color_stop, linear_gradient,
    prelude::FluentBuilder,
    px,
};
use quay_core::{Profile, Protocol};
use quay_ui::{empty_state::EmptyState, prelude::*, scroll, text_field::text_state, theme::oklch};

use crate::commands::OpenSettings;
use crate::screens::dialogs::ConfirmDialog;
use crate::screens::tag_color;
use crate::state::AppState;

pub(super) enum Chosen {
    Connect(Box<Profile>),
    Edit(Box<Profile>),
    New,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shown {
    All,
    Favorites,
}

/// The saved connections, with a search field.
pub(super) struct Connections {
    state: AppState,
    search: Entity<InputState>,
    shown: Shown,
    _changes: [Subscription; 2],
}

impl EventEmitter<Chosen> for Connections {}

impl Connections {
    pub fn new(state: AppState, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = text_state("", "Search by name, host or tag", window, cx);
        let changes = [
            cx.observe(&state.profiles, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                &search,
                window,
                |connections, _, event: &InputEvent, _, cx| match event {
                    InputEvent::Change => cx.notify(),
                    InputEvent::PressEnter { .. } => {
                        if let Some(first) = connections.matching(cx).first() {
                            cx.emit(Chosen::Connect(Box::new(first.clone())));
                        }
                    }
                    _ => {}
                },
            ),
        ];
        Self {
            state,
            search,
            shown: Shown::All,
            _changes: changes,
        }
    }

    fn matching(&self, cx: &App) -> Vec<Profile> {
        let wanted = self.search.read(cx).value().trim().to_lowercase();
        let profiles = self.state.profiles.read(cx).all().iter();
        profiles
            .filter(|profile| self.shown == Shown::All || profile.favorite)
            .filter(|profile| matches(profile, &wanted))
            .cloned()
            .collect()
    }

    fn ask_to_remove(&self, profile: &Profile, window: &mut Window, cx: &mut Context<Self>) {
        let (id, profiles) = (profile.id, self.state.profiles.clone());
        let dialog = ConfirmDialog::new(
            format!("Remove {}?", profile.title()),
            "The connection, its bookmarks and its saved password are removed from this computer. Nothing changes on the server.",
            "Remove",
        )
        .danger()
        .on_confirm(move |_, cx| profiles.update(cx, |profiles, cx| profiles.remove(id, cx)));
        dialog.open(window, cx);
    }
}

fn matches(profile: &Profile, wanted: &str) -> bool {
    let tag = profile.tag.map_or("", |tag| tag.name());
    [&profile.name, &profile.host, &profile.user, tag]
        .iter()
        .any(|text| text.to_lowercase().contains(wanted))
}

impl Render for Connections {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.colors();
        let all = self.state.profiles.read(cx).all();
        let (count, favorites) = (all.len(), all.iter().filter(|profile| profile.favorite).count());
        let head = line().justify_between().child(title("Connections")).child(
            Button::new("new-connection", "New")
                .icon(Icon::Plus)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(Chosen::New))),
        );
        let tabs = line()
            .gap(px(2.))
            .line_below(cx)
            .child(self.tab("All", count, Shown::All, window, cx))
            .child(self.tab("Favorites", favorites, Shown::Favorites, window, cx));
        let matching = self.matching(cx);
        let list = if matching.is_empty() {
            let empty = match (count, self.shown) {
                (0, _) => EmptyState::new(Icon::Server, "No connections yet")
                    .text("Fill in the form and connect. Saved connections show up here."),
                (_, Shown::Favorites) if favorites == 0 => {
                    EmptyState::new(Icon::Star, "No favorites").text("Mark a connection with the star in its menu.")
                }
                _ => EmptyState::new(Icon::Search, "Nothing found"),
            };
            div().flex_1().min_h_0().child(empty)
        } else {
            let cards = matching
                .into_iter()
                .enumerate()
                .map(|(index, profile)| self.card(index, profile, window, cx))
                .collect::<Vec<_>>();
            div().flex_1().min_h_0().child(
                scroll::vertical("connections").size_full().child(
                    column()
                        .id("cards")
                        .on_key_down(walk_with_arrows)
                        .gap(px(4.))
                        .children(cards),
                ),
            )
        };
        let footer = line()
            .justify_between()
            .pt(px(12.))
            .line_above(cx)
            .child(code_small("SFTP · FTP · FTPS").color(colors.text_2))
            .child(
                Button::new("settings", "Settings")
                    .ghost()
                    .icon(Icon::Settings)
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenSettings), cx)),
            );
        div()
            .flex()
            .flex_col()
            .size_full()
            .gap(px(14.))
            .child(head)
            .child(
                TextField::new(&self.search)
                    .icon(Icon::Search)
                    .accessible_label("Search connections"),
            )
            .child(tabs)
            .child(list)
            .child(footer)
    }
}

impl Connections {
    fn tab(
        &self,
        name: &'static str,
        count: usize,
        shown: Shown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let colors = cx.colors();
        let is_active = self.shown == shown;
        div()
            .id(name)
            .aria_label(name)
            .keyboard_stop(name, window, cx)
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(12.))
            .py(px(8.))
            .cursor_pointer()
            .text_color(if is_active { colors.text_1 } else { colors.text_2 })
            .hover(|tab| tab.text_color(colors.text_2))
            .on_click(cx.listener(move |connections, _, _, cx| {
                connections.shown = shown;
                cx.notify();
            }))
            .child(strong(name).size(12.))
            .child(
                div()
                    .px(px(5.))
                    .rounded(px(3.))
                    .bg(colors.surface_2)
                    .child(code_small(count.to_string()).size(10.).color(colors.text_2)),
            )
            .when(is_active, |tab| {
                tab.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom(px(-1.))
                        .h(px(1.))
                        .bg(colors.accent),
                )
            })
    }

    fn card(
        &self,
        index: usize,
        profile: Profile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let colors = cx.colors();
        let tag = profile.tag.map(|tag| Chip::new(tag.name()).color(tag_color(tag, cx)));
        let used = profile.last_used.map(crate::format::date).unwrap_or_default();
        let (opened, this) = (profile.clone(), cx.entity());
        let menu_profile = profile.clone();
        let content = div()
            .id(("connection", index))
            .aria_label(profile.title().to_owned())
            .keyboard_stop(("connection", index), window, cx)
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(12.))
            .px(px(12.))
            .py(px(10.))
            .rounded(px(10.))
            .border_1()
            .border_color(gpui_kit::transparent_black())
            .cursor_pointer()
            .hover(|card| card.bg(colors.surface_1).border_color(colors.line))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(Chosen::Connect(Box::new(opened.clone())))))
            .child(protocol_mark(profile.protocol, cx))
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        line()
                            .gap(px(6.))
                            .child(strong(profile.title().to_owned()).size(13.5).truncate())
                            .when(profile.favorite, |row| {
                                row.child(icon(Icon::Star).size(11.).color(colors.warn))
                            }),
                    )
                    .child(code_small(profile.address()).truncate().color(colors.text_2)),
            )
            .children(tag)
            .child(code_small(used).color(colors.text_2))
            .child(icon(Icon::ChevronRight).color(colors.text_3));
        ContextMenu::new(("connection-menu", index), move |_, _| menu(&this, &menu_profile))
            .flex()
            .w_full()
            .child(content)
    }
}

fn menu(connections: &Entity<Connections>, profile: &Profile) -> Menu {
    let item = |label: &str, run: fn(&mut Connections, &Profile, &mut Window, &mut Context<Connections>)| {
        let (connections, profile) = (connections.clone(), profile.clone());
        MenuItem::new(label.to_owned()).on_select(move |_, window, cx| {
            connections.update(cx, |connections, cx| run(connections, &profile, window, cx));
        })
    };
    let star = match profile.favorite {
        true => "Remove from favorites",
        false => "Add to favorites",
    };
    Menu::new()
        .item(
            item("Connect", |_, profile, _, cx| {
                cx.emit(Chosen::Connect(Box::new(profile.clone())))
            })
            .icon(Icon::Plug),
        )
        .item(
            item("Edit", |_, profile, _, cx| {
                cx.emit(Chosen::Edit(Box::new(profile.clone())))
            })
            .icon(Icon::Edit),
        )
        .item(
            item(star, |connections, profile, _, cx| {
                let (id, favorite) = (profile.id, !profile.favorite);
                connections.state.profiles.update(cx, |profiles, cx| {
                    profiles.change(id, move |profile| profile.favorite = favorite, cx);
                });
            })
            .icon(Icon::Star),
        )
        .item(
            item("Forget saved password", |connections, profile, _, cx| {
                let id = profile.id;
                connections
                    .state
                    .profiles
                    .update(cx, |profiles, cx| profiles.forget_password(id, cx));
            })
            .icon(Icon::Forget),
        )
        .separator()
        .item(
            item("Remove", |connections, profile, window, cx| {
                connections.ask_to_remove(profile, window, cx)
            })
            .icon(Icon::Trash)
            .danger(),
        )
}

fn protocol_mark(protocol: Protocol, cx: &App) -> impl IntoElement + use<> {
    let hue = match protocol {
        Protocol::Sftp => 230.,
        Protocol::Ftp => 50.,
        Protocol::Ftps | Protocol::FtpsImplicit => 155.,
    };
    let name = match protocol {
        Protocol::FtpsImplicit => "FTPS",
        protocol => protocol.name(),
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(36.))
        .rounded(px(8.))
        .border_1()
        .border_color(cx.colors().line)
        .bg(linear_gradient(
            135.,
            linear_color_stop(oklch(0.32, 0.10, hue), 0.),
            linear_color_stop(oklch(0.18, 0.05, hue), 1.),
        ))
        .child(code_small(name).size(10.).bold().color(oklch(0.85, 0.15, hue)))
}
