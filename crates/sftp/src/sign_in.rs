use std::path::Path;
use std::sync::Arc;

use quay_core::{Auth, ConnectHandler, Credentials, Error, Profile, Prompt, Result, Secret};
use russh::MethodKind;
use russh::client::{AuthResult, Handle, KeyboardInteractiveAuthResponse};
use russh::keys::agent::AgentIdentity;
use russh::keys::agent::client::{AgentClient, AgentStream};
use russh::keys::{PrivateKeyWithHashAlg, load_secret_key};

use crate::client::Client;
use crate::errors;

/// Servers that keep asking are given up on.
const MOST_QUESTIONS: usize = 10;

type Agent = AgentClient<Box<dyn AgentStream + Send + Unpin>>;

pub(crate) async fn sign_in(
    ssh: &mut Handle<Client>,
    profile: &Profile,
    credentials: &Credentials,
    handler: &dyn ConnectHandler,
) -> Result<()> {
    let user = profile.user.as_str();
    let secret = credentials.secret.as_ref();
    let outcome = match &profile.auth {
        Auth::Password => with_password(ssh, user, secret).await?,
        Auth::Key { file } => with_key(ssh, user, file, secret).await?,
        Auth::Agent => with_agent(ssh, user).await?,
        Auth::Anonymous => ssh.authenticate_none(user).await.map_err(errors::ssh)?,
    };
    let AuthResult::Failure {
        remaining_methods,
        partial_success,
    } = outcome
    else {
        return Ok(());
    };
    let is_password = profile.auth == Auth::Password;
    let can_ask = remaining_methods.contains(&MethodKind::KeyboardInteractive);
    if can_ask && (is_password || partial_success) {
        return with_questions(ssh, user, secret.filter(|_| is_password), handler).await;
    }
    Err(Error::SignIn(refusal(&profile.auth, &remaining_methods)))
}

async fn with_password(ssh: &mut Handle<Client>, user: &str, secret: Option<&Secret>) -> Result<AuthResult> {
    let password = secret.map_or("", Secret::expose);
    ssh.authenticate_password(user, password).await.map_err(errors::ssh)
}

async fn with_key(
    ssh: &mut Handle<Client>,
    user: &str,
    file: &Path,
    passphrase: Option<&Secret>,
) -> Result<AuthResult> {
    let passphrase = passphrase.filter(|secret| !secret.is_empty()).map(Secret::expose);
    let key = load_secret_key(file, passphrase).map_err(|error| Error::Key(error.to_string()))?;
    let hash = best_hash(ssh).await?;
    ssh.authenticate_publickey(user, PrivateKeyWithHashAlg::new(Arc::new(key), hash))
        .await
        .map_err(errors::ssh)
}

/// Whether a private key file is locked with a passphrase.
pub fn key_needs_passphrase(file: &Path) -> bool {
    matches!(load_secret_key(file, None), Err(russh::keys::Error::KeyIsEncrypted))
}

async fn with_agent(ssh: &mut Handle<Client>, user: &str) -> Result<AuthResult> {
    let failed = |error: russh::keys::Error| Error::Key(format!("the SSH agent did not answer ({error})"));
    let mut agent = connect_agent().await.map_err(failed)?;
    let identities = agent.request_identities().await.map_err(failed)?;
    if identities.is_empty() {
        return Err(Error::Key("the SSH agent holds no keys".to_owned()));
    }
    let hash = best_hash(ssh).await?;
    let mut last = None;
    for identity in identities {
        let AgentIdentity::PublicKey { key, .. } = identity else {
            continue;
        };
        let outcome = ssh
            .authenticate_publickey_with(user, key, hash, &mut agent)
            .await
            .map_err(|error| Error::Key(error.to_string()))?;
        let is_done = matches!(
            outcome,
            AuthResult::Success
                | AuthResult::Failure {
                    partial_success: true,
                    ..
                }
        );
        if is_done {
            return Ok(outcome);
        }
        last = Some(outcome);
    }
    last.ok_or_else(|| Error::Key("the SSH agent holds no usable keys".to_owned()))
}

#[cfg(unix)]
async fn connect_agent() -> std::result::Result<Agent, russh::keys::Error> {
    Ok(AgentClient::connect_env().await?.dynamic())
}

#[cfg(windows)]
async fn connect_agent() -> std::result::Result<Agent, russh::keys::Error> {
    match AgentClient::connect_named_pipe(r"\\.\pipe\openssh-ssh-agent").await {
        Ok(agent) => Ok(agent.dynamic()),
        Err(_) => Ok(AgentClient::connect_pageant().await?.dynamic()),
    }
}

async fn best_hash(ssh: &Handle<Client>) -> Result<Option<russh::keys::HashAlg>> {
    let best = ssh.best_supported_rsa_hash().await.map_err(errors::ssh)?;
    Ok(best.flatten())
}

/// Answers the first hidden question with the password that was already given, and asks for everything else.
async fn with_questions(
    ssh: &mut Handle<Client>,
    user: &str,
    mut password: Option<&Secret>,
    handler: &dyn ConnectHandler,
) -> Result<()> {
    let refused = || Error::SignIn("the answers were not accepted".to_owned());
    let mut response = ssh
        .authenticate_keyboard_interactive_start(user, None)
        .await
        .map_err(errors::ssh)?;
    for _ in 0..MOST_QUESTIONS {
        let (name, instructions, prompts) = match response {
            KeyboardInteractiveAuthResponse::Success => return Ok(()),
            KeyboardInteractiveAuthResponse::Failure { .. } => return Err(refused()),
            KeyboardInteractiveAuthResponse::InfoRequest {
                name,
                instructions,
                prompts,
            } => (name, instructions, prompts),
        };
        let is_password = matches!(prompts.as_slice(), [prompt] if !prompt.echo);
        let answers = match password.take() {
            _ if prompts.is_empty() => Vec::new(),
            Some(password) if is_password => vec![password.expose().to_owned()],
            _ => {
                let title = if instructions.is_empty() { name } else { instructions };
                let prompts = prompts.into_iter().map(|prompt| Prompt {
                    text: prompt.prompt,
                    shows_answer: prompt.echo,
                });
                let answers = handler.answer(title, prompts.collect()).await.ok_or_else(refused)?;
                answers.iter().map(|answer| answer.expose().to_owned()).collect()
            }
        };
        response = ssh
            .authenticate_keyboard_interactive_respond(answers)
            .await
            .map_err(errors::ssh)?;
    }
    Err(refused())
}

fn refusal(auth: &Auth, accepted: &[MethodKind]) -> String {
    let (tried, method) = match auth {
        Auth::Password => ("the user name or password is wrong", MethodKind::Password),
        Auth::Key { .. } | Auth::Agent => ("no key was accepted for this user", MethodKind::PublicKey),
        Auth::Anonymous => ("it needs a password or a key", MethodKind::None),
    };
    if accepted.is_empty() || accepted.contains(&method) || *auth == Auth::Anonymous {
        return tried.to_owned();
    }
    let names: Vec<_> = accepted
        .iter()
        .filter_map(|method| match method {
            MethodKind::Password => Some("a password"),
            MethodKind::PublicKey => Some("a key"),
            MethodKind::KeyboardInteractive => Some("a password with questions"),
            _ => None,
        })
        .collect();
    format!("this server wants {}", names.join(" or "))
}
