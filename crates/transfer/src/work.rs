use std::io;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use quay_core::{EntryKind, Error, RemoteFs, RemotePath, Result};
use tokio::fs::{self, File};
use tokio::io::{AsyncRead, AsyncSeekExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::time::{sleep, timeout};

use crate::item::Source;
use crate::queue::{NewItem, Shared, Task};
use crate::{Choice, Direction, State, TransferId, local_name};

/// An unused connection is closed after this long.
const IDLE_LIMIT: Duration = Duration::from_secs(60);
const RETRY_PAUSE: Duration = Duration::from_secs(1);
const MOST_TRIES: usize = 3;
const PARTIAL_ENDING: &str = ".quay-part";

pub(crate) async fn run(shared: Arc<Shared>, worker: usize) {
    let mut connection: Option<Arc<dyn RemoteFs>> = None;
    loop {
        let woken = shared.work.notified();
        tokio::pin!(woken);
        // Listening starts before looking, so nothing added in between is missed.
        woken.as_mut().enable();
        if shared.closed.is_cancelled() {
            break;
        }
        if let Some(task) = shared.take(worker) {
            let state = tokio::select! {
                state = try_task(&shared, &task, &mut connection) => state,
                () = task.stop.cancelled() => State::Paused,
                () = shared.closed.cancelled() => break,
            };
            shared.end(&task, state);
            continue;
        }
        tokio::select! {
            woken = timeout(IDLE_LIMIT, woken) => {
                if woken.is_err() && let Some(idle) = connection.take() {
                    idle.disconnect().await;
                }
            }
            () = shared.closed.cancelled() => break,
        }
    }
    if let Some(connection) = connection {
        connection.disconnect().await;
    }
}

/// Runs one transfer, connecting again when the connection is lost on the way.
async fn try_task(shared: &Shared, task: &Task, connection: &mut Option<Arc<dyn RemoteFs>>) -> State {
    let mut partial = task.partial.clone();
    for attempt in 1.. {
        let outcome = async {
            let fs = match connection {
                Some(fs) => fs.clone(),
                None => connection.insert(shared.connector.connect().await?).clone(),
            };
            Run { shared, task, fs }.go(&mut partial).await
        }
        .await;
        match outcome {
            Ok(state) => return state,
            Err(error) if error.is_connection_loss() => {
                *connection = None;
                if attempt == MOST_TRIES {
                    return State::Failed(error.to_string());
                }
                sleep(RETRY_PAUSE).await;
            }
            Err(error) => return State::Failed(error.to_string()),
        }
    }
    unreachable!("the last try always returns")
}

struct Run<'a> {
    shared: &'a Shared,
    task: &'a Task,
    fs: Arc<dyn RemoteFs>,
}

impl Run<'_> {
    async fn go(&self, partial: &mut Option<Source>) -> Result<State> {
        let shown = &self.task.shown;
        match (shown.direction, shown.is_folder) {
            (Direction::Download, true) => self.download_folder().await,
            (Direction::Download, false) => self.download_file(partial).await,
            (Direction::Upload, true) => self.upload_folder().await,
            (Direction::Upload, false) => self.upload_file(partial).await,
        }
    }

    async fn download_folder(&self) -> Result<State> {
        let shown = &self.task.shown;
        let entries = self.fs.list(&shown.remote).await?;
        fs::create_dir_all(&shown.local).await.map_err(Error::Local)?;
        // Links to folders can lead in circles, so only the folder that was asked for is followed.
        let inside = entries
            .iter()
            .filter(|entry| entry.kind != EntryKind::Link { to_folder: true });
        let items = inside.filter_map(|entry| {
            Some(NewItem {
                direction: Direction::Download,
                remote: shown.remote.join(&entry.name).ok()?,
                local: shown.local.join(local_name(&entry.name)),
                is_folder: entry.is_folder(),
                size: entry.size,
            })
        });
        self.shared.add_inside(shown.id, items.collect());
        Ok(State::Done)
    }

    async fn upload_folder(&self) -> Result<State> {
        let shown = &self.task.shown;
        match self.fs.create_folder(&shown.remote).await {
            Ok(()) | Err(Error::AlreadyExists(_)) => {}
            Err(error) => return Err(error),
        }
        let mut items = Vec::new();
        let mut folder = fs::read_dir(&shown.local).await.map_err(Error::Local)?;
        while let Some(item) = folder.next_entry().await.map_err(Error::Local)? {
            let kind = item.file_type().await.map_err(Error::Local)?;
            let leads_to_folder = kind.is_symlink() && item.path().is_dir();
            let remote = item.file_name().to_str().and_then(|name| shown.remote.join(name).ok());
            if let Some(remote) = remote.filter(|_| !leads_to_folder) {
                items.push(NewItem {
                    direction: Direction::Upload,
                    remote,
                    local: item.path(),
                    is_folder: kind.is_dir(),
                    size: None,
                });
            }
        }
        self.shared.add_inside(shown.id, items);
        Ok(State::Done)
    }

    async fn download_file(&self, partial: &mut Option<Source>) -> Result<State> {
        let shown = &self.task.shown;
        let mut target = shown.local.clone();
        if fs::symlink_metadata(&target).await.is_ok() {
            match self.task.choice {
                None => return Ok(State::Asking),
                Some(Choice::Skip) => return Ok(State::Skipped),
                Some(Choice::KeepBoth) => target = free_local_path(&target).await,
                Some(Choice::Replace) if target.is_dir() => {
                    return Err(Error::AlreadyExists(target.display().to_string()));
                }
                Some(Choice::Replace) => {}
            }
        }
        let entry = self.fs.entry(&shown.remote).await?;
        let source = Source {
            size: entry.size,
            modified: entry.modified.and_then(|time| time.try_into().ok()),
        };
        let part = partial_path(&shown.local);
        let offset = match fs::metadata(&part).await {
            Ok(metadata) if partial.as_ref() == Some(&source) => metadata.len(),
            _ => 0,
        };
        self.begin(partial, &source, offset);
        let mut file = File::options()
            .create(true)
            .write(true)
            .truncate(false)
            .open(&part)
            .await
            .map_err(Error::Local)?;
        file.set_len(offset).await.map_err(Error::Local)?;
        file.seek(io::SeekFrom::Start(offset)).await.map_err(Error::Local)?;
        let mut counted = Counted::new(file, self.shared, shown.id, offset);
        self.fs.download(&shown.remote, offset, &mut counted).await?;
        let mut file = counted.inner;
        file.flush().await.map_err(Error::Local)?;
        let length = file.metadata().await.map_err(Error::Local)?.len();
        if source.size.is_some_and(|size| size != length) {
            return Err(Error::Server("the file changed while it was being copied".to_owned()));
        }
        let file = file.into_std().await;
        if let Some(modified) = source.modified {
            // Keeping the date is a courtesy, so a file system that can't is fine.
            let _ = file.set_modified(modified);
        }
        file.sync_all().map_err(Error::Local)?;
        drop(file);
        fs::rename(&part, &target).await.map_err(Error::Local)?;
        Ok(State::Done)
    }

    async fn upload_file(&self, partial: &mut Option<Source>) -> Result<State> {
        let shown = &self.task.shown;
        let metadata = fs::metadata(&shown.local).await.map_err(Error::Local)?;
        let source = Source {
            size: Some(metadata.len()),
            modified: metadata.modified().ok(),
        };
        let existing = match self.fs.entry(&shown.remote).await {
            Ok(entry) => Some(entry),
            Err(Error::NotFound(_)) => None,
            Err(error) => return Err(error),
        };
        let mut target = shown.remote.clone();
        let can_continue = partial.as_ref() == Some(&source);
        let mut in_place = None;
        if let Some(existing) = existing {
            match self.task.choice {
                None => return Ok(State::Asking),
                Some(Choice::Skip) => return Ok(State::Skipped),
                Some(Choice::KeepBoth) => target = self.free_remote_path(&target).await?,
                Some(Choice::Replace) if existing.is_folder() => {
                    return Err(Error::AlreadyExists(target.to_string()));
                }
                Some(Choice::Replace) => in_place = Some(existing.size),
            }
        }
        // An existing file is written in place, which keeps its owner and permissions.
        // A new one gets its name only when it is complete.
        let (written, size) = match in_place {
            Some(size) => (target.clone(), size),
            None => {
                let part = remote_partial_path(&shown.remote)?;
                let size = match self.fs.entry(&part).await {
                    Ok(entry) => entry.size,
                    Err(Error::NotFound(_)) => None,
                    Err(error) => return Err(error),
                };
                (part, size)
            }
        };
        let offset = size.filter(|size| can_continue && *size <= metadata.len()).unwrap_or(0);
        self.begin(partial, &source, offset);
        let mut file = File::open(&shown.local).await.map_err(Error::Local)?;
        file.seek(io::SeekFrom::Start(offset)).await.map_err(Error::Local)?;
        let mut counted = Counted::new(file, self.shared, shown.id, offset);
        self.fs.upload(&written, offset, &mut counted).await?;
        if written != target {
            self.fs.rename(&written, &target).await?;
        }
        Ok(State::Done)
    }

    fn begin(&self, partial: &mut Option<Source>, source: &Source, offset: u64) {
        *partial = Some(source.clone());
        self.shared.change(self.task.shown.id, |item| {
            item.partial = Some(source.clone());
            item.shown.size = source.size;
            item.shown.done = offset;
        });
    }

    async fn free_remote_path(&self, path: &RemotePath) -> Result<RemotePath> {
        let folder = path.parent().unwrap_or_else(RemotePath::root);
        for number in 1.. {
            let candidate = folder.join(&numbered(path.name(), number))?;
            match self.fs.entry(&candidate).await {
                Err(Error::NotFound(_)) => return Ok(candidate),
                Err(error) => return Err(error),
                Ok(_) => {}
            }
        }
        unreachable!("some number is always free")
    }
}

pub(crate) fn partial_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(PARTIAL_ENDING);
    PathBuf::from(name)
}

fn remote_partial_path(path: &RemotePath) -> Result<RemotePath> {
    let folder = path.parent().unwrap_or_else(RemotePath::root);
    folder.join(&format!("{}{PARTIAL_ENDING}", path.name()))
}

async fn free_local_path(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut number = 1;
    loop {
        let candidate = path.with_file_name(numbered(&name, number));
        if fs::symlink_metadata(&candidate).await.is_err() {
            return candidate;
        }
        number += 1;
    }
}

fn numbered(name: &str, number: u32) -> String {
    match name.rsplit_once('.') {
        Some((stem, ending)) if !stem.is_empty() => format!("{stem} ({number}).{ending}"),
        _ => format!("{name} ({number})"),
    }
}

/// Reports every byte that passes.
struct Counted<'a> {
    inner: File,
    shared: &'a Shared,
    id: TransferId,
    done: u64,
}

impl<'a> Counted<'a> {
    fn new(inner: File, shared: &'a Shared, id: TransferId, done: u64) -> Self {
        Self {
            inner,
            shared,
            id,
            done,
        }
    }

    fn count(&mut self, bytes: usize) {
        self.done += bytes as u64;
        self.shared.progress(self.id, self.done);
    }
}

impl AsyncWrite for Counted<'_> {
    fn poll_write(mut self: Pin<&mut Self>, context: &mut Context<'_>, bytes: &[u8]) -> Poll<io::Result<usize>> {
        let written = Pin::new(&mut self.inner).poll_write(context, bytes);
        if let Poll::Ready(Ok(count)) = &written {
            self.count(*count);
        }
        written
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(context)
    }
}

impl AsyncRead for Counted<'_> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let before = buffer.filled().len();
        let read = Pin::new(&mut self.inner).poll_read(context, buffer);
        let count = buffer.filled().len() - before;
        if count > 0 {
            self.count(count);
        }
        read
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_goes_before_the_ending() {
        assert_eq!(numbered("photo.png", 1), "photo (1).png");
        assert_eq!(numbered(".env", 2), ".env (2)");
        assert_eq!(numbered("Makefile", 1), "Makefile (1)");
    }
}
