use std::sync::Arc;

use async_channel::Sender;
use gpui_kit::{
    AnyElement, Context, DismissEvent, Entity, EventEmitter, Focusable, IntoElement, ParentElement, Render, Styled,
    Subscription, Task, Window,
    component::{
        input::{InputEvent, InputState},
        spinner::Spinner,
    },
    div,
    prelude::FluentBuilder,
    px,
};
use quay_core::{
    Auth, ConnectStep, Credentials, Error, IdentityKind, Profile, Prompt, RemotePath, Result, Secret, ServerIdentity,
};
use quay_ui::{
    layout::Notice,
    prelude::*,
    text_field::{password_state, text_state},
    toggle::Checkbox,
};

use crate::session::{AskOnScreen, ConnectNews, Connection, connect};
use crate::state::AppState;

const WIDTH: f32 = 400.;

pub enum AttemptEvent {
    Connected(Box<Connected>),
    /// The user wants to change the connection's settings.
    Edit(Box<Profile>),
}

#[derive(Clone)]
pub struct Connected {
    pub profile: Profile,
    pub credentials: Credentials,
    pub connection: Connection,
    pub home: RemotePath,
}

/// Connects to one server and asks what has to be asked on the way.
pub struct Attempt {
    state: AppState,
    profile: Profile,
    credentials: Credentials,
    remember: bool,
    phase: Phase,
    working: Option<Task<()>>,
    _entered: Vec<Subscription>,
}

enum Phase {
    Working(ConnectStep),
    Secret {
        input: Entity<InputState>,
        problem: Option<String>,
    },
    NewServer {
        identity: ServerIdentity,
        answer: Sender<bool>,
    },
    ChangedServer {
        identity: ServerIdentity,
        before: String,
    },
    Prompts {
        title: String,
        prompts: Vec<Prompt>,
        inputs: Vec<Entity<InputState>>,
        answer: Sender<Vec<Secret>>,
    },
    Failed(String),
}

impl EventEmitter<AttemptEvent> for Attempt {}
impl EventEmitter<DismissEvent> for Attempt {}

impl Attempt {
    /// Without a secret, the saved one is used or the user is asked.
    pub fn new(
        state: AppState,
        profile: Profile,
        secret: Option<Secret>,
        remember: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut attempt = Self {
            state,
            profile,
            credentials: Credentials { secret },
            remember,
            phase: Phase::Working(ConnectStep::Reaching),
            working: None,
            _entered: Vec::new(),
        };
        attempt.find_secret(window, cx);
        attempt
    }

    fn is_saved(&self, cx: &Context<Self>) -> bool {
        self.state.profiles.read(cx).find(self.profile.id).is_some()
    }

    fn find_secret(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.credentials.secret.is_some() {
            self.connect(window, cx);
            return;
        }
        let key = match &self.profile.auth {
            Auth::Agent | Auth::Anonymous => return self.connect(window, cx),
            Auth::Password => None,
            Auth::Key { file } => Some(file.clone()),
        };
        let saved = self.state.profiles.read(cx).password(self.profile.id, cx);
        self.working = Some(cx.spawn_in(window, async move |attempt, cx| {
            let needs_secret = match key {
                Some(key) => {
                    let checking = cx
                        .background_executor()
                        .spawn(async move { quay_sftp::key_needs_passphrase(&key) });
                    checking.await
                }
                None => true,
            };
            let secret = if needs_secret { saved.await } else { None };
            let _ = attempt.update_in(cx, |attempt, window, cx| {
                if needs_secret && secret.is_none() {
                    attempt.ask_secret(None, window, cx);
                } else {
                    attempt.credentials.secret = secret;
                    attempt.connect(window, cx);
                }
            });
        }));
    }

    fn ask_secret(&mut self, problem: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let input = password_state("", window, cx);
        self.listen_to(std::slice::from_ref(&input), window, cx);
        self.phase = Phase::Secret { input, problem };
        cx.notify();
    }

    fn listen_to(&mut self, inputs: &[Entity<InputState>], window: &mut Window, cx: &mut Context<Self>) {
        self._entered = inputs
            .iter()
            .map(|input| {
                cx.subscribe_in(input, window, |attempt, _, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        attempt.confirm(window, cx);
                    }
                })
            })
            .collect();
        if let Some(first) = inputs.first() {
            let focus = first.read(cx).focus_handle(cx);
            window.defer(cx, move |window, cx| focus.focus(window, cx));
        }
    }

    fn connect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.phase = Phase::Working(ConnectStep::Reaching);
        cx.notify();
        let (news, heard) = async_channel::unbounded();
        let services = self.state.services.clone();
        let handler = Arc::new(AskOnScreen {
            news: news.clone(),
            storage: services.storage().clone(),
        });
        let (profile, credentials) = (self.profile.clone(), self.credentials.clone());
        let opening = async move {
            let connection = connect(&profile, &credentials, handler).await?;
            let home = match profile.folder {
                Some(folder) => folder,
                None => connection.fs.home().await?,
            };
            Ok((connection, home))
        };
        let connecting = services.run(async move {
            let outcome = opening.await;
            // An open connection keeps its handler, so the end of the news has to be announced.
            news.close();
            outcome
        });
        self.working = Some(cx.spawn_in(window, async move |attempt, cx| {
            while let Ok(news) = heard.recv().await {
                let is_told = attempt.update_in(cx, |attempt, window, cx| attempt.hear(news, window, cx));
                if is_told.is_err() {
                    return;
                }
            }
            let outcome = connecting.await;
            let _ = attempt.update_in(cx, |attempt, window, cx| attempt.finish(outcome, window, cx));
        }));
    }

    fn hear(&mut self, news: ConnectNews, window: &mut Window, cx: &mut Context<Self>) {
        self.phase = match news {
            ConnectNews::Step(step) => Phase::Working(step),
            ConnectNews::NewServer { identity, answer } => Phase::NewServer { identity, answer },
            ConnectNews::ChangedServer { identity, before } => Phase::ChangedServer { identity, before },
            ConnectNews::Prompts { title, prompts, answer } => {
                let inputs: Vec<_> = prompts
                    .iter()
                    .map(|prompt| match prompt.shows_answer {
                        true => text_state("", "", window, cx),
                        false => password_state("", window, cx),
                    })
                    .collect();
                self.listen_to(&inputs, window, cx);
                Phase::Prompts {
                    title,
                    prompts,
                    inputs,
                    answer,
                }
            }
        };
        cx.notify();
    }

    fn finish(&mut self, outcome: Result<(Connection, RemotePath)>, window: &mut Window, cx: &mut Context<Self>) {
        match outcome {
            Ok((connection, home)) => {
                self.save(cx);
                cx.emit(AttemptEvent::Connected(Box::new(Connected {
                    profile: self.profile.clone(),
                    credentials: self.credentials.clone(),
                    connection,
                    home,
                })));
                cx.emit(DismissEvent);
            }
            Err(Error::Untrusted) if matches!(self.phase, Phase::ChangedServer { .. }) => {}
            Err(error @ (Error::SignIn(_) | Error::Key(_)))
                if matches!(self.profile.auth, Auth::Password | Auth::Key { .. })
                    && self.credentials.secret.is_some() =>
            {
                self.ask_secret(Some(sentence(&error.to_string())), window, cx);
            }
            Err(error) => {
                self.phase = Phase::Failed(sentence(&error.to_string()));
                cx.notify();
            }
        }
    }

    fn save(&self, cx: &mut Context<Self>) {
        if !self.is_saved(cx) {
            return;
        }
        let (id, secret) = (self.profile.id, self.credentials.secret.clone());
        self.state.profiles.update(cx, |profiles, cx| {
            if let Some(secret) = secret.filter(|_| self.remember) {
                profiles.save_password(id, secret, cx);
            }
            let now = jiff::Timestamp::now();
            profiles.change(id, move |profile| profile.last_used = Some(now), cx);
        });
    }

    /// The main button of whatever is asked.
    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.phase {
            Phase::Working(_) => return,
            Phase::Secret { input, .. } => {
                self.credentials.secret = Some(Secret::new(input.read(cx).value().to_string()));
                self.connect(window, cx);
                return;
            }
            Phase::NewServer { answer, .. } => {
                let _ = answer.try_send(true);
            }
            Phase::Prompts { inputs, answer, .. } => {
                let answers = inputs
                    .iter()
                    .map(|input| Secret::new(input.read(cx).value().to_string()));
                let _ = answer.try_send(answers.collect());
            }
            Phase::Failed(_) => return self.find_secret(window, cx),
            Phase::ChangedServer { .. } => return,
        }
        self.phase = Phase::Working(ConnectStep::SigningIn);
        cx.notify();
    }

    fn accept_changed_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Phase::ChangedServer { identity, .. } = &self.phase else {
            return;
        };
        let identity = identity.clone();
        let saving = self
            .state
            .services
            .with_storage(move |storage| storage.accept(&identity));
        self.phase = Phase::Working(ConnectStep::Reaching);
        self.working = Some(cx.spawn_in(window, async move |attempt, cx| {
            let saved = saving.wait().await;
            let _ = attempt.update_in(cx, |attempt, window, cx| match saved {
                Some(Err(error)) => {
                    attempt.phase = Phase::Failed(format!("The new key could not be saved: {error}"));
                    cx.notify();
                }
                _ => attempt.connect(window, cx),
            });
        }));
        cx.notify();
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        self.working = None;
        cx.emit(DismissEvent);
    }
}

/// Starts with a capital letter and ends with a period.
pub fn sentence(text: &str) -> String {
    let mut characters = text.chars();
    let first = characters.next().map(|first| first.to_uppercase().to_string());
    let sentence = first.unwrap_or_default() + characters.as_str();
    if sentence.ends_with(['.', '!', '?']) {
        sentence
    } else {
        sentence + "."
    }
}

impl Render for Attempt {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = match &self.phase {
            Phase::Working(_) => format!("Connecting to {}", self.profile.title()),
            Phase::Secret { .. } if matches!(self.profile.auth, Auth::Key { .. }) => {
                "Unlock the private key".to_owned()
            }
            Phase::Secret { .. } => "Enter the password".to_owned(),
            Phase::NewServer { .. } => "Do you trust this server?".to_owned(),
            Phase::ChangedServer { .. } => "This server's identity has changed".to_owned(),
            Phase::Prompts { title, .. } if !title.trim().is_empty() => title.clone(),
            Phase::Prompts { .. } => "The server asks".to_owned(),
            Phase::Failed(_) => format!("Could not connect to {}", self.profile.title()),
        };
        let content = self.content(cx);
        let dialog = Dialog::new("connecting", title)
            .width(WIDTH)
            .on_close(cx.listener(|attempt, _, _, cx| attempt.cancel(cx)))
            .child(column().gap(px(14.)).p(px(18.)).child(content));
        self.buttons(cx)
            .into_iter()
            .fold(dialog, |dialog, button| dialog.footer(button))
    }
}

impl Attempt {
    fn content(&self, cx: &mut Context<Self>) -> AnyElement {
        let content = column()
            .gap(px(14.))
            .child(code(self.profile.address()).truncate().color(cx.colors().text_3));
        match &self.phase {
            Phase::Working(step) => content.child(steps(*step, self.profile.protocol.is_encrypted(), cx)),
            Phase::Secret { input, problem } => {
                let name = match self.profile.auth {
                    Auth::Key { .. } => "Passphrase",
                    _ => "Password",
                };
                let remember = Checkbox::new("remember", self.remember)
                    .label("Remember in the system keychain")
                    .on_change(cx.listener(|attempt, remember, _, cx| {
                        attempt.remember = *remember;
                        cx.notify();
                    }));
                content
                    .children(problem.clone().map(Notice::error))
                    .child(Field::new(name, TextField::new(input).password().accessible_label(name)))
                    .when(self.is_saved(cx), |content| content.child(remember))
            }
            Phase::NewServer { identity, .. } => match &identity.kind {
                IdentityKind::SshKey { algorithm } => content
                    .child(body("You have not connected to this server before. Compare its key with one from a source you trust, such as your hosting provider.").wrap())
                    .child(fingerprint(algorithm, &identity.fingerprint)),
                IdentityKind::Certificate { problem } => content
                    .child(Notice::warning(sentence(problem)))
                    .child(body("Someone could be reading along. Only go on if you know why this certificate isn't trusted.").wrap())
                    .child(fingerprint("Certificate", &identity.fingerprint)),
            },
            Phase::ChangedServer { identity, before } => content
                .child(Notice::error("Someone may be pretending to be this server. Quay did not connect and sent nothing."))
                .child(body("The key also changes when a server is reinstalled. Ask the person who runs it before you accept the new key.").wrap())
                .child(fingerprint("Before", before))
                .child(fingerprint("Now", &identity.fingerprint)),
            Phase::Prompts { prompts, inputs, .. } => {
                content.children(prompts.iter().zip(inputs).map(|(prompt, input)| {
                    let text = prompt.text.trim().trim_end_matches(':').to_owned();
                    Field::new(text.clone(), TextField::new(input).accessible_label(text))
                }))
            }
            Phase::Failed(reason) => content.child(Notice::error(reason.clone())),
        }
        .into_any_element()
    }

    fn buttons(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let cancel = Button::new("cancel", "Cancel").on_click(cx.listener(|attempt, _, _, cx| attempt.cancel(cx)));
        let confirm = |label: &'static str, cx: &mut Context<Self>| {
            Button::new("confirm", label)
                .primary()
                .on_click(cx.listener(|attempt, _, window, cx| attempt.confirm(window, cx)))
        };
        let mut buttons = Vec::new();
        if matches!(self.phase, Phase::Failed(_)) {
            let edit = Button::new("edit", "Edit connection").on_click(cx.listener(|attempt, _, _, cx| {
                cx.emit(AttemptEvent::Edit(Box::new(attempt.profile.clone())));
                attempt.cancel(cx);
            }));
            buttons.push(edit.into_any_element());
        }
        buttons.push(spacer().into_any_element());
        buttons.push(cancel.into_any_element());
        let main = match &self.phase {
            Phase::Working(_) => None,
            Phase::Secret { .. } | Phase::Prompts { .. } => Some(confirm("Continue", cx)),
            Phase::NewServer { .. } => Some(confirm("Trust and connect", cx)),
            Phase::Failed(_) => Some(confirm("Try again", cx)),
            Phase::ChangedServer { .. } => {
                let accept = Button::new("accept-key", "Accept the new key")
                    .danger()
                    .on_click(cx.listener(|attempt, _, window, cx| attempt.accept_changed_key(window, cx)));
                Some(accept)
            }
        };
        buttons.extend(main.map(IntoElement::into_any_element));
        buttons
    }
}

fn fingerprint(name: &str, fingerprint: &str) -> impl IntoElement + use<> {
    column()
        .gap(px(4.))
        .child(caption(name.to_owned()))
        .child(code(fingerprint.to_owned()).wrap())
}

fn steps(current: ConnectStep, is_encrypted: bool, cx: &Context<Attempt>) -> impl IntoElement + use<> {
    let colors = cx.colors();
    let shown = ConnectStep::ALL
        .into_iter()
        .filter(|step| is_encrypted || *step != ConnectStep::Securing);
    let steps = shown.map(|step| {
        let text = match step {
            ConnectStep::Reaching => "Reaching the server",
            ConnectStep::Securing => "Securing the connection",
            ConnectStep::SigningIn => "Signing in",
            ConnectStep::Opening => "Opening files",
        };
        let tick = div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(16.))
            .rounded_full();
        let (tick, ink) = if step < current {
            let tick = tick
                .bg(colors.ok.opacity(0.18))
                .child(icon(Icon::Check).size(10.).color(colors.ok));
            (tick, colors.text_2)
        } else if step == current {
            (tick.child(Spinner::new().color(colors.accent)), colors.text_1)
        } else {
            (tick.bg(colors.surface_3), colors.text_3)
        };
        line().gap(px(8.)).child(tick).child(body(text).size(12.).color(ink))
    });
    column().gap(px(6.)).children(steps)
}
