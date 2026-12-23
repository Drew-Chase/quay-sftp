use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// An absolute path on a server. It always uses `/`, whatever system the app runs on.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub struct RemotePath(String);

impl RemotePath {
    pub fn root() -> Self {
        Self("/".to_owned())
    }

    /// Reads a path that a person typed or a server sent. `.` and `..` are resolved, never above the root.
    /// Characters that could end a protocol command are dropped.
    pub fn new(path: &str) -> Self {
        let path = path.replace(['\0', '\r', '\n'], "");
        let mut parts: Vec<&str> = Vec::new();
        for part in path.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop();
                }
                name => parts.push(name),
            }
        }
        Self(format!("/{}", parts.join("/")))
    }

    /// Adds one name. A name that would lead anywhere else is refused.
    pub fn join(&self, name: &str) -> Result<Self> {
        if !is_plain_name(name) {
            return Err(Error::InvalidName(name.to_owned()));
        }
        let separator = if self.is_root() { "" } else { "/" };
        Ok(Self(format!("{}{separator}{name}", self.0)))
    }

    pub fn parent(&self) -> Option<Self> {
        let (parent, name) = self.0.rsplit_once('/')?;
        match (parent, name) {
            (_, "") => None,
            ("", _) => Some(Self::root()),
            _ => Some(Self(parent.to_owned())),
        }
    }

    pub fn name(&self) -> &str {
        self.0.rsplit_once('/').map_or("", |(_, name)| name)
    }

    pub fn is_root(&self) -> bool {
        self.0 == "/"
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Every folder on the way here, from the root to this path itself.
    pub fn trail(&self) -> Vec<Self> {
        let mut trail: Vec<_> = std::iter::successors(Some(self.clone()), Self::parent).collect();
        trail.reverse();
        trail
    }

    /// Whether this is `folder` or something inside it.
    pub fn is_within(&self, folder: &Self) -> bool {
        folder.is_root()
            || self
                .0
                .strip_prefix(&folder.0)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    }
}

pub(crate) fn is_plain_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains(['/', '\0', '\r', '\n'])
}

impl fmt::Display for RemotePath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl From<String> for RemotePath {
    fn from(path: String) -> Self {
        Self::new(&path)
    }
}

impl From<RemotePath> for String {
    fn from(path: RemotePath) -> Self {
        path.0
    }
}

#[cfg(test)]
#[path = "../tests/path.rs"]
mod tests;
