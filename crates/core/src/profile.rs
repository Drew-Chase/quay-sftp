use std::path::PathBuf;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::RemotePath;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    #[default]
    Sftp,
    Ftp,
    /// FTP that switches to TLS after connecting.
    Ftps,
    /// FTP over TLS from the first byte.
    FtpsImplicit,
}

impl Protocol {
    pub const ALL: [Self; 4] = [Self::Sftp, Self::Ftp, Self::Ftps, Self::FtpsImplicit];

    pub fn name(self) -> &'static str {
        match self {
            Self::Sftp => "SFTP",
            Self::Ftp => "FTP",
            Self::Ftps => "FTPS",
            Self::FtpsImplicit => "FTPS implicit",
        }
    }

    pub fn default_port(self) -> u16 {
        match self {
            Self::Sftp => 22,
            Self::Ftp | Self::Ftps => 21,
            Self::FtpsImplicit => 990,
        }
    }

    pub fn is_encrypted(self) -> bool {
        self != Self::Ftp
    }

    pub fn has_shell(self) -> bool {
        self == Self::Sftp
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "method")]
pub enum Auth {
    #[default]
    Password,
    Key {
        file: PathBuf,
    },
    /// The keys held by the system's SSH agent.
    Agent,
    /// FTP's anonymous account.
    Anonymous,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tag {
    Production,
    Staging,
    Development,
    Personal,
}

impl Tag {
    pub const ALL: [Self; 4] = [Self::Production, Self::Staging, Self::Development, Self::Personal];

    pub fn name(self) -> &'static str {
        match self {
            Self::Production => "prod",
            Self::Staging => "staging",
            Self::Development => "dev",
            Self::Personal => "personal",
        }
    }
}

/// A saved connection. It never holds a password.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub id: Uuid,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub protocol: Protocol,
    pub host: String,
    pub port: u16,
    #[serde(default)]
    pub user: String,
    #[serde(default)]
    pub auth: Auth,
    /// The folder to open. The server's own choice when missing.
    #[serde(default)]
    pub folder: Option<RemotePath>,
    #[serde(default)]
    pub tag: Option<Tag>,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub bookmarks: Vec<RemotePath>,
    #[serde(default)]
    pub last_used: Option<Timestamp>,
}

impl Profile {
    pub fn new(protocol: Protocol, host: impl Into<String>, user: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: String::new(),
            protocol,
            host: host.into(),
            port: protocol.default_port(),
            user: user.into(),
            auth: Auth::default(),
            folder: None,
            tag: None,
            favorite: false,
            bookmarks: Vec::new(),
            last_used: None,
        }
    }

    pub fn title(&self) -> &str {
        if self.name.is_empty() { &self.host } else { &self.name }
    }

    /// `user@host`, with the port only when it isn't the usual one.
    pub fn address(&self) -> String {
        let user = if self.user.is_empty() {
            String::new()
        } else {
            format!("{}@", self.user)
        };
        let port = if self.port == self.protocol.default_port() {
            String::new()
        } else {
            format!(":{}", self.port)
        };
        format!("{user}{}{port}", self.host)
    }
}

#[cfg(test)]
#[path = "../tests/profile.rs"]
mod tests;
