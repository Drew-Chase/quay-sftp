use std::sync::Arc;
use std::time::Duration;

use quay_core::{ConnectHandler, ConnectStep, Credentials, Error, Profile, Result};
use russh::client::{Config, Handle, connect_stream};
use russh::{Disconnect, SshId};
use russh_sftp::client::SftpSession;
use tokio::net::TcpStream;
use tokio::sync::OnceCell;
use tokio::time::{sleep, timeout};

use crate::client::{Client, KeyCheck};
use crate::owners::Owners;
use crate::shell::Shell;
use crate::{errors, shell, sign_in};

const REACH_LIMIT: Duration = Duration::from_secs(15);
const HANDSHAKE_LIMIT: Duration = Duration::from_secs(20);
const REQUEST_LIMIT_SECONDS: u64 = 30;
const KEEPALIVE: Duration = Duration::from_secs(30);

/// One signed-in SSH connection.
pub struct SftpConnection {
    pub(crate) ssh: Handle<Client>,
    pub(crate) sftp: SftpSession,
    pub(crate) owners: OnceCell<Owners>,
}

impl SftpConnection {
    pub async fn connect(
        profile: &Profile,
        credentials: &Credentials,
        handler: Arc<dyn ConnectHandler>,
    ) -> Result<Self> {
        handler.step(ConnectStep::Reaching);
        let stream = reach(&profile.host, profile.port).await?;
        handler.step(ConnectStep::Securing);
        let mut ssh = secure(stream, profile, &handler).await?;
        handler.step(ConnectStep::SigningIn);
        sign_in::sign_in(&mut ssh, profile, credentials, handler.as_ref()).await?;
        handler.step(ConnectStep::Opening);
        let sftp = open_sftp(&ssh).await?;
        Ok(Self {
            ssh,
            sftp,
            owners: OnceCell::new(),
        })
    }

    /// Starts the user's shell on the same connection.
    pub async fn shell(&self, columns: u32, rows: u32) -> Result<Shell> {
        shell::open(&self.ssh, columns, rows).await
    }

    pub(crate) async fn close(&self) {
        let _ = self.sftp.close().await;
        let _ = self.ssh.disconnect(Disconnect::ByApplication, "", "en").await;
    }
}

async fn reach(host: &str, port: u16) -> Result<TcpStream> {
    let unreachable = |reason: String| Error::Unreachable {
        host: host.to_owned(),
        reason,
    };
    let stream = timeout(REACH_LIMIT, TcpStream::connect((host, port)))
        .await
        .map_err(|_| unreachable("it did not answer in time".to_owned()))?
        .map_err(|error| unreachable(error.to_string()))?;
    // Typing in the shell sends tiny packets that shouldn't wait for each other.
    let _ = stream.set_nodelay(true);
    Ok(stream)
}

async fn secure(stream: TcpStream, profile: &Profile, handler: &Arc<dyn ConnectHandler>) -> Result<Handle<Client>> {
    let mut config = Config::default();
    config.client_id = SshId::Standard("SSH-2.0-Quay".into());
    config.keepalive_interval = Some(KEEPALIVE);
    config.nodelay = true;
    let check = Arc::new(KeyCheck::default());
    let client = Client {
        host: profile.host.clone(),
        port: profile.port,
        handler: handler.clone(),
        state: check.clone(),
    };
    let too_slow = async {
        sleep(HANDSHAKE_LIMIT).await;
        if check.was_asked() {
            std::future::pending::<()>().await;
        }
    };
    tokio::select! {
        connected = connect_stream(Arc::new(config), stream, client) => connected.map_err(|error| {
            if check.was_refused() { Error::Untrusted } else { errors::ssh(error) }
        }),
        () = too_slow => Err(Error::TimedOut),
    }
}

async fn open_sftp(ssh: &Handle<Client>) -> Result<SftpSession> {
    let opening = async {
        let channel = ssh.channel_open_session().await.map_err(errors::ssh)?;
        channel.request_subsystem(true, "sftp").await.map_err(errors::ssh)?;
        let config = russh_sftp::client::Config {
            request_timeout_secs: REQUEST_LIMIT_SECONDS,
            max_concurrent_reads: 64,
            max_concurrent_writes: 64,
            ..Default::default()
        };
        SftpSession::new_with_config(channel.into_stream(), config)
            .await
            .map_err(|_| Error::Unsupported("SFTP for this user"))
    };
    timeout(HANDSHAKE_LIMIT, opening).await.map_err(|_| Error::TimedOut)?
}
