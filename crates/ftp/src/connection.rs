use std::net::SocketAddr;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use quay_core::{
    Auth, ConnectHandler, ConnectStep, Credentials, Error, IdentityKind, Profile, Protocol, Result, Secret,
    ServerIdentity,
};
use suppaftp::tokio::AsyncRustlsFtpStream;
use suppaftp::types::FileType;
use suppaftp::{FtpError, Mode, Status};
use tokio::net::TcpStream;
use tokio::sync::{Mutex, MutexGuard};
use tokio::time::timeout;

use crate::errors;
use crate::tls::Tls;

const REACH_LIMIT: Duration = Duration::from_secs(15);
const SIGN_IN_LIMIT: Duration = Duration::from_secs(30);

pub(crate) type Stream = AsyncRustlsFtpStream;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Features {
    pub(crate) machine_listing: bool,
}

/// A signed-in FTP user. The server allows one action at a time and closes idle connections, so the connection
/// behind this is opened again when needed.
pub struct FtpConnection {
    profile: Profile,
    secret: Secret,
    tls: Option<Tls>,
    pub(crate) features: Features,
    stream: Mutex<Option<Stream>>,
    is_closed: AtomicBool,
}

/// The connection, taken out for one action. Unless it is handed back with [`Lease::finish`] it is dropped, because
/// nobody knows which replies are still on their way after an action was cancelled.
pub(crate) struct Lease<'a> {
    slot: MutexGuard<'a, Option<Stream>>,
    stream: Stream,
    pub(crate) is_reused: bool,
}

impl FtpConnection {
    pub async fn connect(
        profile: &Profile,
        credentials: &Credentials,
        handler: Arc<dyn ConnectHandler>,
    ) -> Result<Self> {
        let secret = credentials.secret.clone().unwrap_or_default();
        let step = |step| handler.step(step);
        let mut tls = new_tls(profile, None)?;
        let mut opened = open(profile, &secret, tls.as_ref(), &step).await;
        if let Some(doubt) = tls.as_ref().filter(|_| opened.is_err()).and_then(Tls::take_doubt) {
            let identity = ServerIdentity {
                host: profile.host.clone(),
                port: profile.port,
                kind: IdentityKind::Certificate { problem: doubt.problem },
                fingerprint: doubt.fingerprint.clone(),
            };
            if !handler.trust(identity).await {
                return Err(Error::Untrusted);
            }
            tls = new_tls(profile, Some(doubt.fingerprint))?;
            opened = open(profile, &secret, tls.as_ref(), &step).await;
        }
        let mut stream = opened?;
        handler.step(ConnectStep::Opening);
        let features = ask_features(&mut stream).await;
        Ok(Self {
            profile: profile.clone(),
            secret,
            tls,
            features,
            stream: Mutex::new(Some(stream)),
            is_closed: AtomicBool::new(false),
        })
    }

    /// Waits for the action before this one, and connects again when the connection is gone.
    pub(crate) async fn lease(&self) -> Result<Lease<'_>> {
        let mut slot = self.stream.lock().await;
        if self.is_closed.load(Ordering::Acquire) {
            return Err(Error::Disconnected);
        }
        let reused = slot.take();
        let is_reused = reused.is_some();
        let stream = match reused {
            Some(stream) => stream,
            None => {
                let mut stream = open(&self.profile, &self.secret, self.tls.as_ref(), &|_| {}).await?;
                ask_features(&mut stream).await;
                stream
            }
        };
        Ok(Lease {
            slot,
            stream,
            is_reused,
        })
    }

    pub(crate) async fn close(&self) {
        self.is_closed.store(true, Ordering::Release);
        if let Some(mut stream) = self.stream.lock().await.take() {
            let _ = timeout(Duration::from_secs(2), stream.quit()).await;
        }
    }
}

impl Lease<'_> {
    /// Hands the connection back, unless the error says it is broken.
    pub(crate) fn finish<T>(self, outcome: Result<T>) -> Result<T> {
        let Self { mut slot, stream, .. } = self;
        let is_broken = matches!(
            outcome,
            Err(Error::Disconnected | Error::TimedOut | Error::Local(_) | Error::Unreachable { .. })
        );
        *slot = (!is_broken).then_some(stream);
        outcome
    }
}

impl Deref for Lease<'_> {
    type Target = Stream;

    fn deref(&self) -> &Stream {
        &self.stream
    }
}

impl DerefMut for Lease<'_> {
    fn deref_mut(&mut self) -> &mut Stream {
        &mut self.stream
    }
}

fn new_tls(profile: &Profile, accepted: Option<String>) -> Result<Option<Tls>> {
    let needs_tls = matches!(profile.protocol, Protocol::Ftps | Protocol::FtpsImplicit);
    needs_tls
        .then(|| Tls::new(accepted).map_err(|error| Error::Server(error.to_string())))
        .transpose()
}

async fn open(
    profile: &Profile,
    secret: &Secret,
    tls: Option<&Tls>,
    step: &(dyn Fn(ConnectStep) + Sync),
) -> Result<Stream> {
    step(ConnectStep::Reaching);
    let socket = reach(&profile.host, profile.port).await?;
    let peer = socket.peer_addr().map_err(|error| errors::stream(&error))?;
    let signing_in = async {
        step(ConnectStep::Securing);
        let mut stream = secure(socket, peer, profile, tls).await?;
        step(ConnectStep::SigningIn);
        let (user, password) = match profile.auth {
            Auth::Anonymous => ("anonymous", "anonymous@"),
            _ => (profile.user.as_str(), secret.expose()),
        };
        stream.login(user, password).await?;
        stream.transfer_type(FileType::Binary).await?;
        // The address a server behind a router names is often its private one.
        stream.set_passive_nat_workaround(true);
        if peer.is_ipv6() {
            stream.set_mode(Mode::ExtendedPassive);
        }
        Ok(stream)
    };
    timeout(SIGN_IN_LIMIT, signing_in)
        .await
        .map_err(|_| Error::TimedOut)?
        .map_err(|error: FtpError| match errors::ftp(error, "") {
            Error::Unsupported(_) if tls.is_some() => Error::Unsupported("FTPS"),
            error => error,
        })
}

async fn reach(host: &str, port: u16) -> Result<TcpStream> {
    let unreachable = |reason: String| Error::Unreachable {
        host: host.to_owned(),
        reason,
    };
    timeout(REACH_LIMIT, TcpStream::connect((host, port)))
        .await
        .map_err(|_| unreachable("it did not answer in time".to_owned()))?
        .map_err(|error| unreachable(error.to_string()))
}

async fn secure(
    socket: TcpStream,
    peer: SocketAddr,
    profile: &Profile,
    tls: Option<&Tls>,
) -> std::result::Result<Stream, FtpError> {
    let host = profile.host.as_str();
    match (tls, profile.protocol) {
        (Some(tls), Protocol::FtpsImplicit) => {
            drop(socket);
            let mut stream = Stream::connect_secure_implicit(peer, tls.connector(), host).await?;
            // Without these the files themselves would be sent unencrypted.
            stream.custom_command("PBSZ 0", &[Status::CommandOk]).await?;
            stream.custom_command("PROT P", &[Status::CommandOk]).await?;
            Ok(stream)
        }
        (Some(tls), _) => {
            let stream = Stream::connect_with_stream(socket).await?;
            stream.into_secure(tls.connector(), host).await
        }
        (None, _) => Stream::connect_with_stream(socket).await,
    }
}

async fn ask_features(stream: &mut Stream) -> Features {
    let Ok(Ok(features)) = timeout(SIGN_IN_LIMIT, stream.feat()).await else {
        return Features::default();
    };
    if features.contains_key("UTF8") {
        let _ = timeout(SIGN_IN_LIMIT, stream.opts("UTF8", Some("ON"))).await;
    }
    Features {
        machine_listing: features.contains_key("MLST") || features.contains_key("MLSD"),
    }
}
