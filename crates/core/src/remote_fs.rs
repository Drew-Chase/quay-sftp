use async_trait::async_trait;
use tokio::io::{AsyncRead, AsyncWrite};

use crate::{Entry, Permissions, RemotePath, Result};

pub type RemoteReader<'a> = &'a mut (dyn AsyncRead + Send + Unpin);
pub type RemoteWriter<'a> = &'a mut (dyn AsyncWrite + Send + Unpin);

/// The files of one connected server.
///
/// Calls may overlap. An implementation that can do only one thing at a time makes the others wait.
/// Dropping a call cancels it and leaves the connection usable, or closed with [`Error::Disconnected`]
/// from then on.
///
/// [`Error::Disconnected`]: crate::Error::Disconnected
#[async_trait]
pub trait RemoteFs: Send + Sync {
    /// The folder the server puts this user in.
    async fn home(&self) -> Result<RemotePath>;

    async fn list(&self, folder: &RemotePath) -> Result<Vec<Entry>>;

    /// Follows links.
    async fn entry(&self, path: &RemotePath) -> Result<Entry>;

    async fn create_folder(&self, path: &RemotePath) -> Result<()>;

    /// Creates an empty file and fails when the name is taken.
    async fn create_file(&self, path: &RemotePath) -> Result<()>;

    /// Fails when the new name is taken.
    async fn rename(&self, from: &RemotePath, to: &RemotePath) -> Result<()>;

    /// Moves `from` over `to`, replacing it. Not every server can do that in one step.
    async fn replace(&self, from: &RemotePath, to: &RemotePath) -> Result<()>;

    /// Removes a file or a link, never what the link leads to.
    async fn remove_file(&self, path: &RemotePath) -> Result<()>;

    /// Removes an empty folder.
    async fn remove_folder(&self, path: &RemotePath) -> Result<()>;

    async fn set_permissions(&self, path: &RemotePath, permissions: Permissions) -> Result<()>;

    /// Copies a file from the server, starting `offset` bytes in.
    async fn download(&self, path: &RemotePath, offset: u64, into: RemoteWriter<'_>) -> Result<()>;

    /// Copies a file to the server. At offset 0 the file is replaced, otherwise `from` is added after the first
    /// `offset` bytes.
    async fn upload(&self, path: &RemotePath, offset: u64, from: RemoteReader<'_>) -> Result<()>;

    /// Fails when the connection is gone, and keeps an idle one open.
    async fn check(&self) -> Result<()>;

    async fn disconnect(&self);
}
