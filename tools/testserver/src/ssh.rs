use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use russh::keys::ssh_key::LineEnding;
use russh::keys::{Algorithm, HashAlg, PrivateKey, PublicKey};
use russh::server::{Auth, ChannelOpenHandle, Config, Msg, Response, Session, VerifiedPublicKey, run_stream};
use russh::{Channel, ChannelId, Disconnect, MethodKind, MethodSet, Pty};
use tokio::net::TcpListener;
use tokio::sync::watch;

use crate::sftp::{Files, Modes};
use crate::shell::Shell;
use crate::{CAREFUL_USER, CODE, PASSWORD, USER};

/// An SSH server with SFTP and a small pretend shell. It stops when dropped, cutting every connection.
pub struct SshServer {
    port: u16,
    fingerprint: String,
    client_key: PrivateKey,
    /// Every connection ends when this is dropped.
    _open: watch::Sender<()>,
}

impl SshServer {
    /// Port 0 picks a free one.
    pub async fn start(root: PathBuf, port: u16) -> anyhow::Result<Self> {
        let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519)?;
        let client_key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519)?;
        let fingerprint = key.public_key().fingerprint(HashAlg::Sha256).to_string();
        let mut config = Config::default();
        config.keys = vec![key];
        config.auth_rejection_time = Duration::from_millis(50);
        config.auth_rejection_time_initial = Some(Duration::ZERO);
        config.methods = MethodSet::from(
            [
                MethodKind::Password,
                MethodKind::PublicKey,
                MethodKind::KeyboardInteractive,
            ]
            .as_slice(),
        );
        let config = Arc::new(config);
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
        let port = listener.local_addr()?.port();
        let visitor = Visitor {
            root,
            modes: Modes::default(),
            accepted_key: client_key.public_key().clone(),
            channels: HashMap::new(),
            shells: HashMap::new(),
            answered_password: false,
        };
        let (open, closed) = watch::channel(());
        tokio::spawn(accept(listener, config, visitor, closed));
        Ok(Self {
            port,
            fingerprint,
            client_key,
            _open: open,
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    /// Writes the private key that the server accepts, protected by a passphrase when one is given.
    pub fn write_client_key(&self, path: &Path, passphrase: Option<&str>) -> anyhow::Result<()> {
        let key = match passphrase {
            Some(passphrase) => self.client_key.encrypt(&mut rand::rng(), passphrase)?,
            None => self.client_key.clone(),
        };
        std::fs::write(path, key.to_openssh(LineEnding::LF)?.as_bytes())?;
        Ok(())
    }
}

async fn accept(listener: TcpListener, config: Arc<Config>, visitor: Visitor, mut closed: watch::Receiver<()>) {
    loop {
        let stream = tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => stream,
                Err(_) => return,
            },
            _ = closed.changed() => return,
        };
        let (config, visitor, mut closed) = (config.clone(), visitor.visit(), closed.clone());
        tokio::spawn(async move {
            let Ok(session) = run_stream(config, stream, visitor).await else {
                return;
            };
            let handle = session.handle();
            tokio::select! {
                _ = session => {}
                _ = closed.changed() => {
                    let _ = handle.disconnect(Disconnect::ByApplication, String::new(), String::new()).await;
                }
            }
        });
    }
}

struct Visitor {
    root: PathBuf,
    modes: Modes,
    accepted_key: PublicKey,
    channels: HashMap<ChannelId, Channel<Msg>>,
    shells: HashMap<ChannelId, Arc<Mutex<Shell>>>,
    answered_password: bool,
}

impl Visitor {
    fn visit(&self) -> Self {
        Self {
            root: self.root.clone(),
            modes: self.modes.clone(),
            accepted_key: self.accepted_key.clone(),
            channels: HashMap::new(),
            shells: HashMap::new(),
            answered_password: false,
        }
    }
}

impl russh::server::Handler for Visitor {
    type Error = russh::Error;

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        if user == USER && password == PASSWORD {
            return Ok(Auth::Accept);
        }
        Ok(Auth::Reject {
            proceed_with_methods: Some(MethodSet::from([MethodKind::KeyboardInteractive].as_slice())),
            partial_success: false,
        })
    }

    async fn auth_publickey(&mut self, user: &str, key: VerifiedPublicKey<'_>) -> Result<Auth, Self::Error> {
        let is_known = user == USER && key.public_key.key_data() == self.accepted_key.key_data();
        Ok(if is_known { Auth::Accept } else { Auth::reject() })
    }

    async fn auth_keyboard_interactive<'a>(
        &'a mut self,
        user: &str,
        _: &str,
        response: Option<Response<'a>>,
    ) -> Result<Auth, Self::Error> {
        let ask = |text: &'static str| Auth::Partial {
            name: "".into(),
            instructions: "".into(),
            prompts: vec![(text.into(), false)].into(),
        };
        let Some(mut response) = response else {
            self.answered_password = false;
            return Ok(ask("Password: "));
        };
        let answer = response.next().unwrap_or_default();
        if user != CAREFUL_USER {
            return Ok(Auth::reject());
        }
        if self.answered_password {
            let is_right = answer == CODE.as_bytes();
            return Ok(if is_right { Auth::Accept } else { Auth::reject() });
        }
        self.answered_password = answer == PASSWORD.as_bytes();
        Ok(if self.answered_password {
            ask("Code: ")
        } else {
            Auth::reject()
        })
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<Msg>,
        reply: ChannelOpenHandle,
        _: &mut Session,
    ) -> Result<(), Self::Error> {
        self.channels.insert(channel.id(), channel);
        reply.accept().await;
        Ok(())
    }

    async fn subsystem_request(
        &mut self,
        channel: ChannelId,
        name: &str,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        match self.channels.remove(&channel) {
            Some(stream) if name == "sftp" => {
                session.channel_success(channel)?;
                russh_sftp::server::run(stream.into_stream(), Files::new(&self.root, &self.modes)).await;
                Ok(())
            }
            _ => session.channel_failure(channel),
        }
    }

    async fn pty_request(
        &mut self,
        channel: ChannelId,
        _: &str,
        columns: u32,
        rows: u32,
        _: u32,
        _: u32,
        _: &[(Pty, u32)],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let shell = Shell::new(self.root.clone(), columns, rows);
        self.shells.insert(channel, Arc::new(Mutex::new(shell)));
        session.channel_success(channel)
    }

    async fn window_change_request(
        &mut self,
        channel: ChannelId,
        columns: u32,
        rows: u32,
        _: u32,
        _: u32,
        _: &mut Session,
    ) -> Result<(), Self::Error> {
        if let Some(shell) = self.shells.get(&channel) {
            shell
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .resize(columns, rows);
        }
        Ok(())
    }

    async fn shell_request(&mut self, channel: ChannelId, session: &mut Session) -> Result<(), Self::Error> {
        let Some(shell) = self.shells.get(&channel) else {
            return session.channel_failure(channel);
        };
        // Real servers also send other messages before they confirm the shell, so clients must cope with that.
        let greeting = shell.lock().unwrap_or_else(PoisonError::into_inner).greeting();
        session.data(channel, greeting)?;
        session.channel_success(channel)
    }

    async fn data(&mut self, channel: ChannelId, data: &[u8], session: &mut Session) -> Result<(), Self::Error> {
        let Some(shell) = self.shells.get(&channel) else {
            return Ok(());
        };
        let (output, has_ended) = shell.lock().unwrap_or_else(PoisonError::into_inner).type_bytes(data);
        session.data(channel, output)?;
        if has_ended {
            session.exit_status_request(channel, 0)?;
            session.close(channel)?;
        }
        Ok(())
    }
}
