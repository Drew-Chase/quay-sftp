use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use quay_core::{ConnectHandler, IdentityKind, ServerIdentity};
use russh::keys::{HashAlg, PublicKeyOrCertificate};

/// Asks about the server's key before anything secret is sent.
pub(crate) struct Client {
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) handler: Arc<dyn ConnectHandler>,
    pub(crate) state: Arc<KeyCheck>,
}

#[derive(Default)]
pub(crate) struct KeyCheck {
    asked: AtomicBool,
    refused: AtomicBool,
}

impl KeyCheck {
    /// The question can be open for minutes, so time limits stop once it is asked.
    pub(crate) fn was_asked(&self) -> bool {
        self.asked.load(Ordering::Acquire)
    }

    pub(crate) fn was_refused(&self) -> bool {
        self.refused.load(Ordering::Acquire)
    }
}

impl russh::client::Handler for Client {
    type Error = russh::Error;

    async fn check_server_key(&mut self, key: &PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        let key = match key {
            PublicKeyOrCertificate::PublicKey { key, .. } => key.key_data().clone(),
            PublicKeyOrCertificate::Certificate(certificate) => certificate.public_key().clone(),
        };
        let identity = ServerIdentity {
            host: self.host.clone(),
            port: self.port,
            kind: IdentityKind::SshKey {
                algorithm: key.algorithm().to_string(),
            },
            fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
        };
        self.state.asked.store(true, Ordering::Release);
        let trusted = self.handler.trust(identity).await;
        self.state.refused.store(!trusted, Ordering::Release);
        Ok(trusted)
    }
}
