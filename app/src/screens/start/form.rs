use std::path::PathBuf;

use gpui_kit::{
    App, Context, Entity, EventEmitter, Focusable, InteractiveElement, IntoElement, ParentElement, Render, Styled,
    Subscription, Window,
    component::input::{InputEvent, InputState},
    div,
    prelude::FluentBuilder,
    px,
};
use quay_core::{Auth, Profile, Protocol, RemotePath, Secret, Tag};
use quay_ui::{
    layout::Notice,
    prelude::*,
    segmented::SegmentedControl,
    select::Select,
    text_field::{password_state, text_state},
    toast::{self, Toast},
    toggle::{Checkbox, Switch},
};

use super::StartEvent;
use crate::commands::ImportSshConfig;
use crate::screens::tag_color;
use crate::session::Address;
use crate::state::AppState;

const FAMILIES: [Protocol; 3] = [Protocol::Sftp, Protocol::Ftp, Protocol::Ftps];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Method {
    Password,
    Key,
    Agent,
    Anonymous,
}

impl Method {
    fn name(self) -> &'static str {
        match self {
            Self::Password => "Password",
            Self::Key => "Private key",
            Self::Agent => "SSH agent",
            Self::Anonymous => "Anonymous",
        }
    }

    fn offered(protocol: Protocol) -> &'static [Self] {
        match protocol {
            Protocol::Sftp => &[Self::Password, Self::Key, Self::Agent],
            _ => &[Self::Password, Self::Anonymous],
        }
    }
}

pub(super) struct ConnectionForm {
    state: AppState,
    /// The saved connection that is being changed.
    editing: Option<Profile>,
    protocol: Protocol,
    method: Method,
    host: Entity<InputState>,
    port: Entity<InputState>,
    user: Entity<InputState>,
    secret: Entity<InputState>,
    name: Entity<InputState>,
    folder: Entity<InputState>,
    key: Option<PathBuf>,
    tag: Option<Tag>,
    is_favorite: bool,
    saves: bool,
    remembers: bool,
    shows_more: bool,
    problem: Option<(Wrong, &'static str)>,
    _entered: Vec<Subscription>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Wrong {
    Host,
    Port,
    User,
    Key,
}

impl EventEmitter<StartEvent> for ConnectionForm {}

impl ConnectionForm {
    pub fn new(state: AppState, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let host = text_state("", "example.com", window, cx);
        let port = text_state("", "22", window, cx);
        let user = text_state("", "user", window, cx);
        let secret = password_state("Ask me later", window, cx);
        let name = text_state("", "My server", window, cx);
        let folder = text_state("", "/var/www", window, cx);
        let entered = [&host, &port, &user, &secret, &name, &folder].map(|input| {
            cx.subscribe_in(input, window, |form, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => form.connect(window, cx),
                InputEvent::Change => {
                    form.problem = None;
                    cx.notify();
                }
                _ => {}
            })
        });
        Self {
            state,
            editing: None,
            protocol: Protocol::Sftp,
            method: Method::Password,
            host,
            port,
            user,
            secret,
            name,
            folder,
            key: None,
            tag: None,
            is_favorite: false,
            saves: true,
            remembers: true,
            shows_more: false,
            problem: None,
            _entered: entered.into(),
        }
    }

    pub fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.fill(None, window, cx);
    }

    pub fn edit(&mut self, profile: &Profile, window: &mut Window, cx: &mut Context<Self>) {
        self.fill(Some(profile), window, cx);
    }

    fn fill(&mut self, profile: Option<&Profile>, window: &mut Window, cx: &mut Context<Self>) {
        let blank = Profile::new(Protocol::Sftp, "", "");
        let shown = profile.unwrap_or(&blank);
        let port = match shown.port == shown.protocol.default_port() {
            true => String::new(),
            false => shown.port.to_string(),
        };
        let folder = shown.folder.as_ref().map(|folder| folder.as_str().to_owned());
        for (input, text) in [
            (&self.host, shown.host.clone()),
            (&self.port, port),
            (&self.user, shown.user.clone()),
            (&self.secret, String::new()),
            (&self.name, shown.name.clone()),
            (&self.folder, folder.unwrap_or_default()),
        ] {
            input.update(cx, |input, cx| input.set_value(text, window, cx));
        }
        self.show_protocol(shown.protocol, window, cx);
        (self.method, self.key) = match &shown.auth {
            Auth::Password => (Method::Password, None),
            Auth::Key { file } => (Method::Key, Some(file.clone())),
            Auth::Agent => (Method::Agent, None),
            Auth::Anonymous => (Method::Anonymous, None),
        };
        self.tag = shown.tag;
        self.is_favorite = shown.favorite;
        // A connection that failed before it was saved is edited like a new one.
        let is_saved = self.state.profiles.read(cx).find(shown.id).is_some();
        self.editing = profile.filter(|_| is_saved).cloned();
        self.shows_more = self.editing.is_some();
        self.problem = None;
        self.host.read(cx).focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// Switches the protocol, and the port that an empty field stands for.
    fn show_protocol(&mut self, protocol: Protocol, window: &mut Window, cx: &mut Context<Self>) {
        self.protocol = protocol;
        let port = protocol.default_port().to_string();
        self.port
            .update(cx, |input, cx| input.set_placeholder(port, window, cx));
    }

    fn set_protocol(&mut self, protocol: Protocol, window: &mut Window, cx: &mut Context<Self>) {
        self.show_protocol(protocol, window, cx);
        if !Method::offered(protocol).contains(&self.method) {
            self.method = Method::Password;
        }
        cx.notify();
    }

    fn text(input: &Entity<InputState>, cx: &App) -> String {
        input.read(cx).value().trim().to_owned()
    }

    /// Reads the form. A full address in the host field fills the fields that are empty.
    fn profile(&self, cx: &App) -> Result<Profile, (Wrong, &'static str)> {
        let address = Address::parse(&Self::text(&self.host, cx));
        if address.host.is_empty() || address.host.contains(char::is_whitespace) {
            return Err((Wrong::Host, "Enter the server's name or address"));
        }
        let protocol = address.protocol.unwrap_or(self.protocol);
        let port = match Self::text(&self.port, cx).as_str() {
            "" => address.port.unwrap_or(protocol.default_port()),
            text => match text.parse() {
                Ok(port) if port > 0 => port,
                _ => return Err((Wrong::Port, "Use a number up to 65535")),
            },
        };
        let method = match Method::offered(protocol).contains(&self.method) {
            true => self.method,
            false => Method::Password,
        };
        let user = match Self::text(&self.user, cx) {
            text if text.is_empty() => address.user.unwrap_or_default(),
            text => text,
        };
        if user.is_empty() && method != Method::Anonymous {
            return Err((Wrong::User, "Enter the user name"));
        }
        let auth = match (method, &self.key) {
            (Method::Password, _) => Auth::Password,
            (Method::Agent, _) => Auth::Agent,
            (Method::Anonymous, _) => Auth::Anonymous,
            (Method::Key, Some(file)) => Auth::Key { file: file.clone() },
            (Method::Key, None) => return Err((Wrong::Key, "Choose a private key")),
        };
        let folder = match Self::text(&self.folder, cx) {
            text if text.is_empty() => address.folder,
            text => Some(RemotePath::new(&text)),
        };
        let before = self.editing.clone();
        Ok(Profile {
            name: Self::text(&self.name, cx),
            protocol,
            host: address.host,
            port,
            user,
            auth,
            folder,
            tag: self.tag,
            favorite: self.is_favorite,
            ..before.unwrap_or_else(|| Profile::new(protocol, "", ""))
        })
    }

    fn typed_secret(&self, cx: &App) -> Option<Secret> {
        if !matches!(self.method, Method::Password | Method::Key) {
            return None;
        }
        let secret = Secret::new(self.secret.read(cx).value().to_string());
        Some(secret).filter(|secret| !secret.is_empty())
    }

    fn checked(&mut self, cx: &mut Context<Self>) -> Option<Profile> {
        let checked = self.profile(cx);
        self.problem = checked.as_ref().err().copied();
        cx.notify();
        checked.ok()
    }

    fn connect(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let Some(profile) = self.checked(cx) else { return };
        if self.saves || self.editing.is_some() {
            let saved = profile.clone();
            self.state.profiles.update(cx, |profiles, cx| profiles.save(saved, cx));
            self.editing = Some(profile.clone());
        }
        cx.emit(StartEvent::Connect {
            profile: Box::new(profile),
            secret: self.typed_secret(cx),
            remember: self.remembers,
        });
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(profile) = self.checked(cx) else { return };
        let secret = self.typed_secret(cx).filter(|_| self.remembers);
        let message = format!("{} was saved", profile.title());
        self.state.profiles.update(cx, |profiles, cx| {
            let id = profile.id;
            profiles.save(profile, cx);
            if let Some(secret) = secret {
                profiles.save_password(id, secret, cx);
            }
        });
        toast::show(Toast::success(message), cx);
        self.clear(window, cx);
    }

    fn choose_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choosing = self.state.services.picker.choose_key();
        cx.spawn_in(window, async move |form, cx| {
            if let Some(file) = choosing.await {
                let _ = form.update(cx, |form, cx| {
                    form.key = Some(file);
                    form.problem = None;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn error_at(&self, place: Wrong) -> Option<&'static str> {
        self.problem.filter(|(wrong, _)| *wrong == place).map(|(_, text)| text)
    }
}

impl Render for ConnectionForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.colors();
        let family = match self.protocol {
            Protocol::FtpsImplicit => Protocol::Ftps,
            protocol => protocol,
        };
        let protocol = FAMILIES.iter().position(|other| *other == family);
        let protocol = FAMILIES
            .iter()
            .fold(
                SegmentedControl::new("protocol", "Protocol", protocol),
                |control, family| control.choice(family.name()),
            )
            .on_select(cx.listener(|form, index: &usize, window, cx| {
                form.set_protocol(FAMILIES[*index], window, cx);
            }));
        let head = line()
            .justify_between()
            .child(heading(if self.editing.is_some() {
                "Edit connection"
            } else {
                "Quick connect"
            }))
            .child(protocol);
        let server = line()
            .items_start()
            .gap(px(12.))
            .child(
                div().flex_1().min_w_0().child(
                    Field::new(
                        "Host",
                        TextField::new(&self.host)
                            .accessible_label("Host")
                            .icon(Icon::Globe)
                            .invalid(self.error_at(Wrong::Host).is_some()),
                    )
                    .error(self.error_at(Wrong::Host)),
                ),
            )
            .child(
                div().w(px(96.)).child(
                    Field::new(
                        "Port",
                        TextField::new(&self.port)
                            .accessible_label("Port")
                            .invalid(self.error_at(Wrong::Port).is_some()),
                    )
                    .error(self.error_at(Wrong::Port)),
                ),
            );
        column()
            .id("connection-form")
            .gap(px(14.))
            .p(px(20.))
            .max_w(px(540.))
            .card(cx)
            .child(head)
            .child(server)
            .child(self.sign_in(cx))
            .when(self.protocol == Protocol::Ftp, |form| {
                form.child(Notice::warning(
                    "FTP sends your password and files without encryption. Use SFTP or FTPS if the server offers it.",
                ))
            })
            .child(self.more_button(cx))
            .when(self.shows_more, |form| form.child(self.more(cx)))
            .child(div().h(px(1.)).bg(colors.line))
            .child(self.actions(cx))
    }
}

impl ConnectionForm {
    fn sign_in(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let methods = Method::offered(self.protocol);
        let selected = methods.iter().position(|method| *method == self.method);
        let method = methods
            .iter()
            .fold(
                SegmentedControl::new("method", "Sign in with", selected),
                |control, method| control.choice(method.name()),
            )
            .on_select(cx.listener(|form, index: &usize, _, cx| {
                form.method = Method::offered(form.protocol)[*index];
                form.problem = None;
                cx.notify();
            }));
        let user = Field::new(
            "User",
            TextField::new(&self.user)
                .accessible_label("User")
                .icon(Icon::User)
                .invalid(self.error_at(Wrong::User).is_some()),
        )
        .error(self.error_at(Wrong::User));
        let secret_name = match self.method {
            Method::Key => "Passphrase",
            _ => "Password",
        };
        let secret = Field::new(
            secret_name,
            TextField::new(&self.secret)
                .accessible_label(secret_name)
                .icon(Icon::Lock)
                .password(),
        );
        let has_secret = matches!(self.method, Method::Password | Method::Key);
        let fields = line()
            .items_start()
            .gap(px(12.))
            .child(div().flex_1().min_w_0().child(user))
            .when(has_secret, |fields| {
                fields.child(div().flex_1().min_w_0().child(secret))
            });
        column()
            .gap(px(14.))
            .child(
                column()
                    .items_start()
                    .gap(px(6.))
                    .child(caption("Sign in with"))
                    .child(method),
            )
            .when(self.method != Method::Anonymous, |rows| rows.child(fields))
            .when(self.method == Method::Key, |rows| rows.child(self.key_field(cx)))
    }

    fn key_field(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = cx.colors();
        let (path, ink) = match &self.key {
            Some(key) => (key.display().to_string(), colors.text_1),
            None => ("No key chosen".to_owned(), colors.text_3),
        };
        let choose = Button::new("choose-key", "Choose")
            .on_click(cx.listener(|form, _, window, cx| form.choose_key(window, cx)));
        let row = line()
            .gap(px(10.))
            .child(icon(Icon::Key).color(colors.text_3))
            .child(div().flex_1().min_w_0().child(code(path).truncate().color(ink)))
            .child(choose);
        Field::new("Private key", row).error(self.error_at(Wrong::Key))
    }

    fn more_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mark = match self.shows_more {
            true => Icon::ChevronDown,
            false => Icon::ChevronRight,
        };
        line().child(
            Button::new("more", "Name, folder and tag")
                .ghost()
                .icon(mark)
                .on_click(cx.listener(|form, _, _, cx| {
                    form.shows_more = !form.shows_more;
                    cx.notify();
                })),
        )
    }

    fn more(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tag = self.tag.and_then(|tag| Tag::ALL.iter().position(|other| *other == tag));
        let options = std::iter::once(quay_ui::select::SelectOption::new("None"))
            .chain(Tag::ALL.map(|tag| quay_ui::select::SelectOption::new(tag.name()).color(tag_color(tag, cx))));
        let tag = Select::new("tag", "Tag", Some(tag.map_or(0, |index| index + 1)))
            .options(options)
            .on_select(cx.listener(|form, index: &usize, _, cx| {
                form.tag = index.checked_sub(1).map(|index| Tag::ALL[index]);
                cx.notify();
            }));
        let favorite = Switch::new("favorite", self.is_favorite)
            .label("Favorite")
            .on_change(cx.listener(|form, on: &bool, _, cx| {
                form.is_favorite = *on;
                cx.notify();
            }));
        let implicit = Switch::new("implicit", self.protocol == Protocol::FtpsImplicit)
            .label("Implicit TLS (older servers, port 990)")
            .on_change(cx.listener(|form, on: &bool, window, cx| {
                let protocol = if *on { Protocol::FtpsImplicit } else { Protocol::Ftps };
                form.set_protocol(protocol, window, cx);
            }));
        let two = |left: Field, right: Field| {
            line()
                .items_start()
                .gap(px(12.))
                .child(div().flex_1().min_w_0().child(left))
                .child(div().flex_1().min_w_0().child(right))
        };
        let name = Field::new("Name", TextField::new(&self.name).accessible_label("Name"));
        let folder = Field::new(
            "Folder to open",
            TextField::new(&self.folder).accessible_label("Folder to open"),
        );
        column()
            .gap(px(14.))
            .child(two(name, folder))
            .child(two(
                Field::new("Tag", tag),
                Field::new("List", div().py(px(6.)).child(favorite)),
            ))
            .when(
                matches!(self.protocol, Protocol::Ftps | Protocol::FtpsImplicit),
                |more| more.child(implicit),
            )
    }

    fn actions(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let has_secret = matches!(self.method, Method::Password | Method::Key);
        let saves = Checkbox::new("save", self.saves)
            .label("Save connection")
            .on_change(cx.listener(|form, on: &bool, _, cx| {
                form.saves = *on;
                cx.notify();
            }));
        let remembers = Checkbox::new("remember", self.remembers)
            .label("Remember password")
            .on_change(cx.listener(|form, on: &bool, _, cx| {
                form.remembers = *on;
                cx.notify();
            }));
        let is_editing = self.editing.is_some();
        let cancel = Button::new("cancel-edit", "Cancel")
            .ghost()
            .on_click(cx.listener(|form, _, window, cx| form.clear(window, cx)));
        let save =
            Button::new("save-connection", "Save").on_click(cx.listener(|form, _, window, cx| form.save(window, cx)));
        let import = Button::new("import", "Import .ssh/config")
            .ghost()
            .icon(Icon::Upload)
            .on_click(|_, window, cx| window.dispatch_action(Box::new(ImportSshConfig), cx));
        let connect = Button::new("connect", "Connect")
            .primary()
            .icon(Icon::Plug)
            .on_click(cx.listener(|form, _, window, cx| form.connect(window, cx)));
        column()
            .gap(px(14.))
            .child(
                line()
                    .flex_wrap()
                    .gap_x(px(18.))
                    .when(!is_editing, |row| row.child(saves))
                    .when(has_secret && (self.saves || is_editing), |row| row.child(remembers)),
            )
            .child(
                line()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(connect)
                    .child(save)
                    .when(is_editing, |row| row.child(cancel))
                    .when(!is_editing, |row| row.child(spacer()).child(import)),
            )
    }
}
