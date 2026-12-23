use std::io::ErrorKind;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use libunftp::ServerBuilder;
use tempfile::TempDir;
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use unftp_core::auth::{AuthenticationError, Authenticator, Credentials, Principal};
use unftp_sbe_fs::Filesystem;

use crate::{PASSWORD, USER};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Security {
    None,
    /// Explicit FTPS with a certificate nobody trusts yet.
    Tls,
}

/// An FTP server. It stops when dropped.
pub struct FtpServer {
    port: u16,
    task: JoinHandle<()>,
    _certificate: Option<TempDir>,
}

impl FtpServer {
    /// Port 0 picks a free one.
    pub async fn start(root: PathBuf, port: u16, security: Security) -> anyhow::Result<Self> {
        // The server library opens its own port, so a free one is found first.
        let probe = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
        let port = probe.local_addr()?.port();
        drop(probe);
        let storage = Box::new(move || Filesystem::new(root.clone()).expect("the served folder can be opened"));
        let mut builder = ServerBuilder::new(storage).authenticator(Arc::new(OneUser));
        let mut certificate = None;
        if security == Security::Tls {
            let folder = tempfile::tempdir()?;
            let made = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()])?;
            let (public, private) = (folder.path().join("cert.pem"), folder.path().join("key.pem"));
            std::fs::write(&public, made.cert.pem())?;
            std::fs::write(&private, made.signing_key.serialize_pem())?;
            builder = builder.ftps(public, private);
            certificate = Some(folder);
        }
        let server = builder.build()?;
        let task = tokio::spawn(async move {
            if let Err(error) = server.listen(format!("127.0.0.1:{port}")).await {
                eprintln!("the FTP server stopped: {error}");
            }
        });
        wait_until_open(port).await?;
        Ok(Self {
            port,
            task,
            _certificate: certificate,
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for FtpServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn wait_until_open(port: u16) -> anyhow::Result<()> {
    for _ in 0..100 {
        match TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await {
            Ok(_) => return Ok(()),
            Err(error) if error.kind() == ErrorKind::ConnectionRefused => {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            Err(error) => return Err(error.into()),
        }
    }
    anyhow::bail!("the FTP server did not start")
}

#[derive(Debug)]
struct OneUser;

#[async_trait]
impl Authenticator for OneUser {
    async fn authenticate(&self, user: &str, credentials: &Credentials) -> Result<Principal, AuthenticationError> {
        let is_known = user == USER && credentials.password.as_deref() == Some(PASSWORD);
        if is_known {
            Ok(Principal {
                username: user.to_owned(),
            })
        } else {
            Err(AuthenticationError::BadPassword)
        }
    }
}
