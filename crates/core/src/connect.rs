use std::fmt;

use async_trait::async_trait;

/// A password or passphrase. It never shows up in debug output.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Secret([hidden])")
    }
}

#[derive(Clone, Debug, Default)]
pub struct Credentials {
    /// The password, or the passphrase of the private key.
    pub secret: Option<Secret>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ConnectStep {
    Reaching,
    Securing,
    SigningIn,
    Opening,
}

impl ConnectStep {
    pub const ALL: [Self; 4] = [Self::Reaching, Self::Securing, Self::SigningIn, Self::Opening];
}

/// What a server shows to prove who it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerIdentity {
    pub host: String,
    pub port: u16,
    pub kind: IdentityKind,
    /// `SHA256:` and the hash of the key or certificate.
    pub fingerprint: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IdentityKind {
    SshKey {
        algorithm: String,
    },
    /// A certificate this computer doesn't trust, and why.
    Certificate {
        problem: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prompt {
    pub text: String,
    pub shows_answer: bool,
}

/// Answers the questions that come up while connecting.
#[async_trait]
pub trait ConnectHandler: Send + Sync {
    fn step(&self, _step: ConnectStep) {}

    /// Whether to go on with this server. Nothing secret has been sent yet.
    async fn trust(&self, identity: ServerIdentity) -> bool;

    /// Asks for more than the password, such as a one-time code. `None` gives up.
    async fn answer(&self, _title: String, _prompts: Vec<Prompt>) -> Option<Vec<Secret>> {
        None
    }
}
