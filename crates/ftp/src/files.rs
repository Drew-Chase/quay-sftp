use std::future::Future;
use std::time::Duration;

use async_trait::async_trait;
use quay_core::{
    CopyError, Entry, EntryKind, Error, Permissions, RemoteFs, RemotePath, RemoteReader, RemoteWriter, Result, copy,
    replace_keeping_backup,
};
use suppaftp::FtpResult;
use tokio::time::timeout;

use crate::connection::{FtpConnection, Lease, Stream};
use crate::{errors, listing};

const ACTION_LIMIT: Duration = Duration::from_secs(60);

async fn within<T>(action: impl Future<Output = FtpResult<T>>, path: &RemotePath) -> Result<T> {
    timeout(ACTION_LIMIT, action)
        .await
        .map_err(|_| Error::TimedOut)?
        .map_err(|error| errors::ftp(error, path.as_str()))
}

impl FtpConnection {
    async fn list_once(&self, lease: &mut Lease<'_>, folder: &RemotePath) -> Result<Vec<Entry>> {
        if self.features.machine_listing {
            let lines = within(lease.mlsd(Some(folder.as_str())), folder).await?;
            return Ok(entries(&lines, listing::machine_line));
        }
        // Options and spaces in a path confuse some servers, so the folder is entered first.
        within(lease.cwd(folder.as_str()), folder).await?;
        let with_hidden = within(lease.list(Some("-a")), folder).await;
        let lines = match with_hidden {
            Ok(lines) if !lines.is_empty() => lines,
            Err(error) if error.is_connection_loss() => return Err(error),
            _ => within(lease.list(None), folder).await?,
        };
        Ok(entries(&lines, listing::human_line))
    }

    async fn entry_once(&self, lease: &mut Lease<'_>, path: &RemotePath) -> Result<Entry> {
        if path.is_root() {
            return Ok(Entry::new("", EntryKind::Folder));
        }
        if self.features.machine_listing {
            match within(lease.mlst(Some(path.as_str())), path).await {
                Ok(line) => {
                    let read = listing::machine_line(&line);
                    let mut entry = read.unwrap_or_else(|| Entry::new(path.name(), EntryKind::Folder));
                    path.name().clone_into(&mut entry.name);
                    return Ok(entry);
                }
                // Servers word a missing file in many ways. The folder's listing settles it.
                Err(Error::Server(_)) => {}
                Err(error) => return Err(error),
            }
        }
        let folder = path.parent().unwrap_or_else(RemotePath::root);
        let found = self.list_once(lease, &folder).await?;
        found
            .into_iter()
            .find(|entry| entry.name == path.name())
            .ok_or_else(|| Error::NotFound(path.to_string()))
    }

    async fn refuse_taken(&self, lease: &mut Lease<'_>, path: &RemotePath) -> Result<()> {
        match self.entry_once(lease, path).await {
            Ok(_) => Err(Error::AlreadyExists(path.to_string())),
            Err(Error::NotFound(_)) => Ok(()),
            Err(error) => Err(error),
        }
    }

    async fn run<T>(&self, path: &RemotePath, action: impl AsyncFnOnce(&mut Stream) -> FtpResult<T>) -> Result<T> {
        let mut lease = self.lease().await?;
        let outcome = within(action(&mut lease), path).await;
        lease.finish(outcome)
    }
}

fn entries(lines: &[String], read: impl Fn(&str) -> Option<Entry>) -> Vec<Entry> {
    let entries = lines.iter().filter_map(|line| read(line));
    entries.filter(Entry::has_plain_name).collect()
}

#[async_trait]
impl RemoteFs for FtpConnection {
    async fn home(&self) -> Result<RemotePath> {
        let path = self.run(&RemotePath::root(), async |stream| stream.pwd().await).await?;
        Ok(RemotePath::new(&path))
    }

    async fn list(&self, folder: &RemotePath) -> Result<Vec<Entry>> {
        loop {
            let mut lease = self.lease().await?;
            let is_reused = lease.is_reused;
            let outcome = self.list_once(&mut lease, folder).await;
            match lease.finish(outcome) {
                // The server closed an idle connection. Listing again is harmless.
                Err(Error::Disconnected) if is_reused => {}
                outcome => return outcome,
            }
        }
    }

    async fn entry(&self, path: &RemotePath) -> Result<Entry> {
        loop {
            let mut lease = self.lease().await?;
            let is_reused = lease.is_reused;
            let outcome = self.entry_once(&mut lease, path).await;
            match lease.finish(outcome) {
                Err(Error::Disconnected) if is_reused => {}
                outcome => return outcome,
            }
        }
    }

    async fn create_folder(&self, path: &RemotePath) -> Result<()> {
        let mut lease = self.lease().await?;
        let outcome = async {
            self.refuse_taken(&mut lease, path).await?;
            within(lease.mkdir(path.as_str()), path).await
        }
        .await;
        lease.finish(outcome)
    }

    async fn create_file(&self, path: &RemotePath) -> Result<()> {
        let mut lease = self.lease().await?;
        let outcome = async {
            self.refuse_taken(&mut lease, path).await?;
            within(lease.put_file(path.as_str(), &mut tokio::io::empty()), path).await
        }
        .await;
        lease.finish(outcome).map(drop)
    }

    async fn rename(&self, from: &RemotePath, to: &RemotePath) -> Result<()> {
        let mut lease = self.lease().await?;
        let outcome = async {
            self.refuse_taken(&mut lease, to).await?;
            within(lease.rename(from.as_str(), to.as_str()), from).await
        }
        .await;
        lease.finish(outcome)
    }

    async fn replace(&self, from: &RemotePath, to: &RemotePath) -> Result<()> {
        replace_keeping_backup(self, from, to).await
    }

    async fn remove_file(&self, path: &RemotePath) -> Result<()> {
        self.run(path, async |stream| stream.rm(path.as_str()).await).await
    }

    async fn remove_folder(&self, path: &RemotePath) -> Result<()> {
        self.run(path, async |stream| stream.rmdir(path.as_str()).await).await
    }

    async fn set_permissions(&self, path: &RemotePath, permissions: Permissions) -> Result<()> {
        let command = format!("CHMOD {} {path}", permissions.octal());
        self.run(path, async |stream| stream.site(&command).await)
            .await
            .map(drop)
            .map_err(|error| match error {
                Error::Unsupported(_) => Error::Unsupported("changing permissions"),
                error => error,
            })
    }

    async fn download(&self, path: &RemotePath, offset: u64, into: RemoteWriter<'_>) -> Result<()> {
        let mut lease = self.lease().await?;
        let outcome = async {
            let offset = usize::try_from(offset).map_err(|_| Error::Unsupported("files this large"))?;
            within(lease.resume_transfer(offset), path).await?;
            let mut data = within(lease.retr_as_stream(path.as_str()), path).await?;
            copy(&mut data, into).await.map_err(|error| match error {
                CopyError::Read(error) => errors::stream(&error),
                CopyError::Write(error) => Error::Local(error),
            })?;
            within(data.finish(), path).await
        }
        .await;
        lease.finish(outcome)
    }

    async fn upload(&self, path: &RemotePath, offset: u64, from: RemoteReader<'_>) -> Result<()> {
        let mut lease = self.lease().await?;
        let outcome = async {
            let opening = if offset == 0 {
                within(lease.put_with_stream(path.as_str()), path).await
            } else {
                // Adding to the end is supported far more widely than writing at an offset.
                let size = self.entry_once(&mut lease, path).await?.size;
                if size != Some(offset) {
                    return Err(Error::Server("the file changed while it was being sent".to_owned()));
                }
                within(lease.append_with_stream(path.as_str()), path).await
            };
            let mut data = opening?;
            let copied = copy(from, &mut data).await;
            if let Err(CopyError::Read(error)) = copied {
                return Err(Error::Local(error));
            }
            // When the server stops an upload, its reply says why.
            let finished = within(data.finish(), path).await;
            match copied {
                Err(CopyError::Write(error)) => Err(finished.err().unwrap_or_else(|| errors::stream(&error))),
                _ => finished,
            }
        }
        .await;
        lease.finish(outcome)
    }

    async fn check(&self) -> Result<()> {
        self.run(&RemotePath::root(), async |stream| stream.noop().await).await
    }

    async fn disconnect(&self) {
        self.close().await;
    }
}
