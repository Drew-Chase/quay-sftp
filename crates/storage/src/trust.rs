use std::collections::BTreeMap;
use std::path::PathBuf;

use quay_core::{IdentityKind, ServerIdentity};

use crate::{Storage, StorageError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trust {
    /// The user accepted this key or certificate before.
    Known,
    New,
    /// The server used to show another one. This can be an attack.
    Changed {
        before: String,
    },
}

type Accepted = BTreeMap<String, String>;

impl Storage {
    pub fn trust(&self, identity: &ServerIdentity) -> Trust {
        let accepted: Accepted = self.read(&self.trust_file()).unwrap_or_default();
        match accepted.get(&name(identity)) {
            None => Trust::New,
            Some(before) if *before == identity.fingerprint => Trust::Known,
            Some(before) => Trust::Changed { before: before.clone() },
        }
    }

    pub fn accept(&self, identity: &ServerIdentity) -> Result<(), StorageError> {
        self.update(&self.trust_file(), |accepted: &mut Accepted| {
            accepted.insert(name(identity), identity.fingerprint.clone());
        })
    }

    fn trust_file(&self) -> PathBuf {
        self.file("trusted-servers.json")
    }
}

fn name(identity: &ServerIdentity) -> String {
    let kind = match identity.kind {
        IdentityKind::SshKey { .. } => "ssh",
        IdentityKind::Certificate { .. } => "tls",
    };
    format!("{kind}://{}:{}", identity.host.to_lowercase(), identity.port)
}

#[cfg(test)]
#[path = "../tests/trust.rs"]
mod tests;
