use std::io::SeekFrom;
use std::time::Duration;

use async_trait::async_trait;
use futures::{StreamExt, stream};
use jiff::Timestamp;
use quay_core::{
    CopyError, Entry, EntryKind, Error, Permissions, RemoteFs, RemotePath, RemoteReader, RemoteWriter, Result, copy,
    replace_keeping_backup,
};
use russh_sftp::client::error::Error as SftpError;
use russh_sftp::client::fs::File;
use russh_sftp::protocol::{FileAttributes, OpenFlags};
use tokio::io::AsyncSeekExt;
use tokio::time::timeout;

use crate::connection::SftpConnection;
use crate::errors;
use crate::owners::Owners;

const CHECK_LIMIT: Duration = Duration::from_secs(10);
const LINKS_AT_ONCE: usize = 16;

impl SftpConnection {
    fn failure(&self, path: &RemotePath) -> impl Fn(SftpError) -> Error {
        move |error| errors::sftp(error, path.as_str(), self.ssh.is_closed())
    }

    async fn owners(&self) -> &Owners {
        self.owners.get_or_init(|| Owners::load(&self.sftp)).await
    }

    async fn is_taken(&self, path: &RemotePath) -> Result<bool> {
        match self.sftp.symlink_metadata(path.as_str()).await {
            Ok(_) => Ok(true),
            Err(error) => match self.failure(path)(error) {
                Error::NotFound(_) => Ok(false),
                error => Err(error),
            },
        }
    }

    async fn open_at(&self, path: &RemotePath, flags: OpenFlags, offset: u64) -> Result<File> {
        let mut file = self
            .sftp
            .open_with_flags(path.as_str(), flags)
            .await
            .map_err(self.failure(path))?;
        if offset > 0 {
            file.seek(SeekFrom::Start(offset))
                .await
                .map_err(|error| errors::stream(error, path.as_str(), self.ssh.is_closed()))?;
        }
        Ok(file)
    }
}

#[async_trait]
impl RemoteFs for SftpConnection {
    async fn home(&self) -> Result<RemotePath> {
        let path = self
            .sftp
            .canonicalize(".")
            .await
            .map_err(self.failure(&RemotePath::root()))?;
        Ok(RemotePath::new(&path))
    }

    async fn list(&self, folder: &RemotePath) -> Result<Vec<Entry>> {
        let found = self
            .sftp
            .read_dir(folder.as_str())
            .await
            .map_err(self.failure(folder))?;
        let owners = self.owners().await;
        let entries = found
            .map(|item| entry(item.file_name(), &item.metadata(), owners))
            .filter(Entry::has_plain_name);
        // Each link needs its own request to learn what it leads to.
        let resolved = stream::iter(entries).map(|mut entry| async move {
            if matches!(entry.kind, EntryKind::Link { .. })
                && let Ok(path) = folder.join(&entry.name)
                && let Ok(target) = self.sftp.metadata(path.as_str()).await
            {
                entry.kind = EntryKind::Link {
                    to_folder: target.is_dir(),
                };
                entry.size = target.size;
            }
            entry
        });
        Ok(resolved.buffered(LINKS_AT_ONCE).collect().await)
    }

    async fn entry(&self, path: &RemotePath) -> Result<Entry> {
        let attributes = self.sftp.metadata(path.as_str()).await.map_err(self.failure(path))?;
        Ok(entry(path.name().to_owned(), &attributes, self.owners().await))
    }

    async fn create_folder(&self, path: &RemotePath) -> Result<()> {
        if self.is_taken(path).await? {
            return Err(Error::AlreadyExists(path.to_string()));
        }
        self.sftp.create_dir(path.as_str()).await.map_err(self.failure(path))
    }

    async fn create_file(&self, path: &RemotePath) -> Result<()> {
        if self.is_taken(path).await? {
            return Err(Error::AlreadyExists(path.to_string()));
        }
        let flags = OpenFlags::CREATE | OpenFlags::EXCLUDE | OpenFlags::WRITE;
        let file = self.open_at(path, flags, 0).await?;
        file.close()
            .await
            .map_err(|error| errors::stream(error, path.as_str(), self.ssh.is_closed()))
    }

    async fn rename(&self, from: &RemotePath, to: &RemotePath) -> Result<()> {
        if self.is_taken(to).await? {
            return Err(Error::AlreadyExists(to.to_string()));
        }
        self.sftp
            .rename(from.as_str(), to.as_str())
            .await
            .map_err(self.failure(from))
    }

    async fn replace(&self, from: &RemotePath, to: &RemotePath) -> Result<()> {
        let done = self
            .sftp
            .posix_rename(from.as_str(), to.as_str())
            .await
            .map_err(self.failure(to))?;
        if done {
            return Ok(());
        }
        replace_keeping_backup(self, from, to).await
    }

    async fn remove_file(&self, path: &RemotePath) -> Result<()> {
        self.sftp.remove_file(path.as_str()).await.map_err(self.failure(path))
    }

    async fn remove_folder(&self, path: &RemotePath) -> Result<()> {
        self.sftp.remove_dir(path.as_str()).await.map_err(self.failure(path))
    }

    async fn set_permissions(&self, path: &RemotePath, permissions: Permissions) -> Result<()> {
        let mut attributes = FileAttributes::empty();
        attributes.permissions = Some(permissions.mode());
        self.sftp
            .set_metadata(path.as_str(), attributes)
            .await
            .map_err(self.failure(path))
    }

    async fn download(&self, path: &RemotePath, offset: u64, into: RemoteWriter<'_>) -> Result<()> {
        let mut file = self.open_at(path, OpenFlags::READ, offset).await?;
        copy(&mut file, into).await.map_err(|error| match error {
            CopyError::Read(error) => errors::stream(error, path.as_str(), self.ssh.is_closed()),
            CopyError::Write(error) => Error::Local(error),
        })
    }

    async fn upload(&self, path: &RemotePath, offset: u64, from: RemoteReader<'_>) -> Result<()> {
        let flags = match offset {
            0 => OpenFlags::CREATE | OpenFlags::TRUNCATE | OpenFlags::WRITE,
            _ => OpenFlags::CREATE | OpenFlags::WRITE,
        };
        let failure = |error| errors::stream(error, path.as_str(), self.ssh.is_closed());
        let mut file = self.open_at(path, flags, offset).await?;
        copy(from, &mut file).await.map_err(|error| match error {
            CopyError::Read(error) => Error::Local(error),
            CopyError::Write(error) => failure(error),
        })?;
        // Closing waits for every write to be confirmed, so a full disk is noticed.
        file.close().await.map_err(failure)
    }

    async fn check(&self) -> Result<()> {
        if self.ssh.is_closed() {
            return Err(Error::Disconnected);
        }
        timeout(CHECK_LIMIT, self.ssh.send_ping())
            .await
            .map_err(|_| Error::Disconnected)?
            .map_err(|_| Error::Disconnected)
    }

    async fn disconnect(&self) {
        self.close().await;
    }
}

fn entry(name: String, attributes: &FileAttributes, owners: &Owners) -> Entry {
    let kind = if attributes.is_dir() {
        EntryKind::Folder
    } else if attributes.is_symlink() {
        EntryKind::Link { to_folder: false }
    } else if attributes.is_regular() || attributes.permissions.is_none() {
        EntryKind::File
    } else {
        EntryKind::Other
    };
    Entry {
        name,
        kind,
        size: attributes.size.filter(|_| kind != EntryKind::Folder),
        modified: attributes
            .mtime
            .and_then(|seconds| Timestamp::from_second(i64::from(seconds)).ok()),
        permissions: attributes.permissions.map(Permissions::from_mode),
        owner: attributes.uid.map(|id| owners.name(id)),
    }
}
