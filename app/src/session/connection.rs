use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use quay_core::{
    ConnectHandler, Credentials, Entry, Permissions, Profile, Protocol, RemoteFs, RemotePath, RemoteReader,
    RemoteWriter, Result, ServerIdentity,
};
use quay_ftp::FtpConnection;
use quay_sftp::SftpConnection;
use quay_storage::{Storage, Trust};
use quay_transfer::Connector;

/// One signed-in connection, whatever its protocol.
#[derive(Clone)]
pub struct Connection {
    pub fs: Arc<dyn RemoteFs>,
    /// Shells run over the same connection. FTP has none.
    pub ssh: Option<Arc<SftpConnection>>,
}

pub async fn connect(
    profile: &Profile,
    credentials: &Credentials,
    handler: Arc<dyn ConnectHandler>,
) -> Result<Connection> {
    if profile.protocol == Protocol::Sftp {
        let ssh = Arc::new(SftpConnection::connect(profile, credentials, handler).await?);
        return Ok(Connection {
            fs: ssh.clone(),
            ssh: Some(ssh),
        });
    }
    let ftp = FtpConnection::connect(profile, credentials, handler).await?;
    Ok(Connection {
        fs: Arc::new(ftp),
        ssh: None,
    })
}

/// Opens the connections that files are copied over, so that browsing stays quick meanwhile.
pub struct TransferConnector {
    pub profile: Profile,
    pub credentials: Credentials,
    pub storage: Arc<Storage>,
    /// The connection used for browsing.
    pub browsing: Arc<RwLock<Arc<dyn RemoteFs>>>,
}

#[async_trait]
impl Connector for TransferConnector {
    async fn connect(&self) -> Result<Arc<dyn RemoteFs>> {
        let handler = Arc::new(OnlyKnown(self.storage.clone()));
        match connect(&self.profile, &self.credentials, handler).await {
            Ok(connection) => Ok(connection.fs),
            Err(error) => {
                // Some servers allow one connection for each user, or ask for a new code each time.
                tracing::info!("transfers use the browsing connection: {error}");
                let browsing = self.browsing.read().unwrap_or_else(|broken| broken.into_inner());
                Ok(Arc::new(Borrowed(browsing.clone())))
            }
        }
    }
}

struct OnlyKnown(Arc<Storage>);

#[async_trait]
impl ConnectHandler for OnlyKnown {
    async fn trust(&self, identity: ServerIdentity) -> bool {
        self.0.trust(&identity) == Trust::Known
    }
}

/// A connection that someone else closes.
struct Borrowed(Arc<dyn RemoteFs>);

#[async_trait]
impl RemoteFs for Borrowed {
    async fn home(&self) -> Result<RemotePath> {
        self.0.home().await
    }

    async fn list(&self, folder: &RemotePath) -> Result<Vec<Entry>> {
        self.0.list(folder).await
    }

    async fn entry(&self, path: &RemotePath) -> Result<Entry> {
        self.0.entry(path).await
    }

    async fn create_folder(&self, path: &RemotePath) -> Result<()> {
        self.0.create_folder(path).await
    }

    async fn create_file(&self, path: &RemotePath) -> Result<()> {
        self.0.create_file(path).await
    }

    async fn rename(&self, from: &RemotePath, to: &RemotePath) -> Result<()> {
        self.0.rename(from, to).await
    }

    async fn replace(&self, from: &RemotePath, to: &RemotePath) -> Result<()> {
        self.0.replace(from, to).await
    }

    async fn remove_file(&self, path: &RemotePath) -> Result<()> {
        self.0.remove_file(path).await
    }

    async fn remove_folder(&self, path: &RemotePath) -> Result<()> {
        self.0.remove_folder(path).await
    }

    async fn set_permissions(&self, path: &RemotePath, permissions: Permissions) -> Result<()> {
        self.0.set_permissions(path, permissions).await
    }

    async fn download(&self, path: &RemotePath, offset: u64, into: RemoteWriter<'_>) -> Result<()> {
        self.0.download(path, offset, into).await
    }

    async fn upload(&self, path: &RemotePath, offset: u64, from: RemoteReader<'_>) -> Result<()> {
        self.0.upload(path, offset, from).await
    }

    async fn check(&self) -> Result<()> {
        self.0.check().await
    }

    async fn disconnect(&self) {}
}
