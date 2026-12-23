use std::sync::{Arc, Mutex, PoisonError};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, aws_lc_rs, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, SignatureScheme};
use rustls_platform_verifier::Verifier;
use suppaftp::tokio::AsyncRustlsConnector;

/// A certificate this computer didn't accept by itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Doubt {
    pub(crate) fingerprint: String,
    pub(crate) problem: String,
}

/// Accepts what the system trusts, plus the one certificate the user accepted.
#[derive(Debug)]
struct Check {
    system: Verifier,
    provider: Arc<CryptoProvider>,
    accepted: Option<String>,
    doubt: Arc<Mutex<Option<Doubt>>>,
}

#[derive(Clone)]
pub(crate) struct Tls {
    config: Arc<ClientConfig>,
    doubt: Arc<Mutex<Option<Doubt>>>,
}

impl Tls {
    pub(crate) fn new(accepted: Option<String>) -> Result<Self, rustls::Error> {
        let provider = Arc::new(aws_lc_rs::default_provider());
        let doubt = Arc::new(Mutex::new(None));
        let check = Check {
            system: Verifier::new(provider.clone())?,
            provider: provider.clone(),
            accepted,
            doubt: doubt.clone(),
        };
        // Data connections reuse this configuration, so they resume the session of the control connection.
        // Some servers refuse them otherwise.
        let config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(check))
            .with_no_client_auth();
        Ok(Self {
            config: Arc::new(config),
            doubt,
        })
    }

    pub(crate) fn connector(&self) -> AsyncRustlsConnector {
        tokio_rustls::TlsConnector::from(self.config.clone()).into()
    }

    pub(crate) fn take_doubt(&self) -> Option<Doubt> {
        self.doubt.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

impl ServerCertVerifier for Check {
    fn verify_server_cert(
        &self,
        certificate: &CertificateDer<'_>,
        chain: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let fingerprint = fingerprint(certificate);
        if self.accepted.as_ref() == Some(&fingerprint) {
            return Ok(ServerCertVerified::assertion());
        }
        self.system
            .verify_server_cert(certificate, chain, name, ocsp, now)
            .inspect_err(|error| {
                let doubt = Doubt {
                    fingerprint,
                    problem: explain(error),
                };
                *self.doubt.lock().unwrap_or_else(PoisonError::into_inner) = Some(doubt);
            })
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(
            message,
            certificate,
            signature,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(
            message,
            certificate,
            signature,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

/// Written like an SSH fingerprint, in hexadecimal like other programs show certificates.
fn fingerprint(certificate: &CertificateDer<'_>) -> String {
    let digest = ::aws_lc_rs::digest::digest(&::aws_lc_rs::digest::SHA256, certificate);
    let pairs: Vec<_> = digest.as_ref().iter().map(|byte| format!("{byte:02X}")).collect();
    format!("SHA256:{}", pairs.join(":"))
}

fn explain(error: &rustls::Error) -> String {
    use rustls::CertificateError as Problem;
    let rustls::Error::InvalidCertificate(problem) = error else {
        return error.to_string();
    };
    match problem {
        Problem::Expired | Problem::ExpiredContext { .. } => "it has expired",
        Problem::NotValidYet | Problem::NotValidYetContext { .. } => "it is not valid yet",
        Problem::NotValidForName | Problem::NotValidForNameContext { .. } => "it was made for another server name",
        Problem::UnknownIssuer => "this computer does not know who issued it",
        Problem::Revoked => "it was revoked",
        other => return format!("{other:?}"),
    }
    .to_owned()
}
