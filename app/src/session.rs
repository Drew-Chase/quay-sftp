mod address;
mod connection;
pub mod listing;
pub mod local;
mod questions;
pub mod text_file;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use gpui_kit::{Context, EventEmitter, Task};
use quay_core::{Credentials, Entry, Error, Profile, RemoteFs, RemotePath, Result};
use quay_sftp::SftpConnection;
use quay_transfer::{Direction, Queue, State, Transfer, TransferId};

use crate::services::{Running, Services};

pub use address::Address;
pub use connection::{Connection, connect};
pub use questions::{AskOnScreen, ConnectNews};

use connection::TransferConnector;

const TIME_BETWEEN_CHECKS: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionEvent {
    /// Something in this folder on the server is not what it was.
    RemoteChanged(RemotePath),
    LocalChanged(PathBuf),
    /// A transfer waits for an answer because its target exists.
    TransferAsks(TransferId),
    TransferFailed(String),
    Lost,
    Reconnected,
}

/// A server the user is signed in to, with its transfers.
pub struct Session {
    services: Services,
    profile: Profile,
    credentials: Credentials,
    connection: Connection,
    home: RemotePath,
    is_lost: bool,
    browsing: Arc<RwLock<Arc<dyn RemoteFs>>>,
    queue: Queue,
    transfers: Rc<Vec<Transfer>>,
    /// Transfers whose end or question was already announced.
    announced: HashSet<(TransferId, bool)>,
    checking: Option<Task<()>>,
    _tasks: [Task<()>; 2],
}

impl EventEmitter<SessionEvent> for Session {}

impl Session {
    pub fn new(
        services: Services,
        profile: Profile,
        credentials: Credentials,
        connection: Connection,
        home: RemotePath,
        transfers_at_once: usize,
        cx: &mut Context<Self>,
    ) -> Self {
        let browsing = Arc::new(RwLock::new(connection.fs.clone()));
        let connector = TransferConnector {
            profile: profile.clone(),
            credentials: credentials.clone(),
            storage: services.storage().clone(),
            browsing: browsing.clone(),
        };
        let queue = Queue::new(services.network(), Arc::new(connector), transfers_at_once);
        let mut changes = queue.changes();
        let following = cx.spawn(async move |session, cx| {
            while changes.changed().await.is_ok() {
                if session.update(cx, Self::follow_transfers).is_err() {
                    return;
                }
            }
        });
        let keeping = cx.spawn(async move |session, cx| {
            loop {
                cx.background_executor().timer(TIME_BETWEEN_CHECKS).await;
                if session.update(cx, Self::check).is_err() {
                    return;
                }
            }
        });
        Self {
            services,
            profile,
            credentials,
            connection,
            home,
            is_lost: false,
            browsing,
            queue,
            transfers: Rc::default(),
            announced: HashSet::new(),
            checking: None,
            _tasks: [following, keeping],
        }
    }

    pub fn services(&self) -> &Services {
        &self.services
    }

    pub fn profile(&self) -> &Profile {
        &self.profile
    }

    pub fn set_bookmarks(&mut self, bookmarks: Vec<RemotePath>, cx: &mut Context<Self>) {
        self.profile.bookmarks = bookmarks;
        cx.notify();
    }

    pub fn credentials(&self) -> &Credentials {
        &self.credentials
    }

    pub fn home(&self) -> &RemotePath {
        &self.home
    }

    pub fn is_lost(&self) -> bool {
        self.is_lost
    }

    pub fn ssh(&self) -> Option<Arc<SftpConnection>> {
        self.connection.ssh.clone()
    }

    /// Runs work on the server away from the UI. Dropping the answer cancels it.
    pub fn run<T, F>(&self, work: impl FnOnce(Arc<dyn RemoteFs>) -> F) -> Running<T>
    where
        T: Send + 'static,
        F: Future<Output = Result<T>> + Send + 'static,
    {
        self.services.run(work(self.connection.fs.clone()))
    }

    pub fn list(&self, folder: &RemotePath) -> Running<Vec<Entry>> {
        let folder = folder.clone();
        self.run(|fs| async move { fs.list(&folder).await })
    }

    /// Looks at the connection when an error suggests it is gone.
    pub fn heard(&mut self, error: &Error, cx: &mut Context<Self>) {
        if error.is_connection_loss() {
            self.check(cx);
        }
    }

    fn check(&mut self, cx: &mut Context<Self>) {
        if self.is_lost || self.checking.is_some() {
            return;
        }
        let checking = self.run(|fs| async move { fs.check().await });
        self.checking = Some(cx.spawn(async move |session, cx| {
            let outcome = checking.await;
            let _ = session.update(cx, |session, cx| {
                session.checking = None;
                if let Err(error) = outcome
                    && error.is_connection_loss()
                {
                    tracing::info!("the connection was lost: {error}");
                    session.is_lost = true;
                    cx.emit(SessionEvent::Lost);
                    cx.notify();
                }
            });
        }));
    }

    pub fn reconnected(&mut self, connection: Connection, cx: &mut Context<Self>) {
        *self.browsing.write().unwrap_or_else(|broken| broken.into_inner()) = connection.fs.clone();
        self.connection = connection;
        self.checking = None;
        self.is_lost = false;
        cx.emit(SessionEvent::Reconnected);
        cx.notify();
    }

    pub fn queue(&self) -> &Queue {
        &self.queue
    }

    pub fn transfers(&self) -> &Rc<Vec<Transfer>> {
        &self.transfers
    }

    pub fn active_transfers(&self) -> usize {
        self.transfers
            .iter()
            .filter(|transfer| !transfer.state.is_over())
            .count()
    }

    pub fn download(&self, folder: &RemotePath, entries: &[Entry], into: &Path) {
        self.queue.download(folder, entries, into);
    }

    pub fn upload(&self, paths: &[PathBuf], into: &RemotePath) {
        self.queue.upload(paths, into);
    }

    fn follow_transfers(&mut self, cx: &mut Context<Self>) {
        self.transfers = Rc::new(self.queue.transfers());
        let mut events = Vec::new();
        for transfer in self.transfers.iter() {
            let is_asking = transfer.state == State::Asking;
            if !is_asking {
                self.announced.remove(&(transfer.id, true));
            }
            if !transfer.state.is_over() {
                self.announced.remove(&(transfer.id, false));
            }
            if !(is_asking || transfer.state.is_over()) || !self.announced.insert((transfer.id, is_asking)) {
                continue;
            }
            let event = match (&transfer.state, transfer.direction) {
                (State::Asking, _) => Some(SessionEvent::TransferAsks(transfer.id)),
                (State::Failed(reason), _) => {
                    Some(SessionEvent::TransferFailed(format!("{}: {reason}", transfer.name())))
                }
                (State::Done, Direction::Upload) => transfer.remote.parent().map(SessionEvent::RemoteChanged),
                (State::Done, Direction::Download) => {
                    let folder = transfer.local.parent();
                    folder.map(|folder| SessionEvent::LocalChanged(folder.to_owned()))
                }
                _ => None,
            };
            if let Some(event) = event.filter(|event| !events.contains(event)) {
                events.push(event);
            }
        }
        for event in events {
            cx.emit(event);
        }
        cx.notify();
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let fs = self.connection.fs.clone();
        self.services.network().spawn(async move { fs.disconnect().await });
    }
}

#[cfg(test)]
#[path = "../tests/session/mod.rs"]
mod tests;
