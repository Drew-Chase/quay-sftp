use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use async_trait::async_trait;
use quay_core::{Entry, RemoteFs, RemotePath, Result};
use tokio::runtime::Handle;
use tokio::sync::{Notify, watch};
use tokio_util::sync::CancellationToken;

use crate::item::Item;
use crate::meter::Meter;
use crate::{Choice, Direction, State, Transfer, TransferId, local_name, work};

/// More connections than this get a user blocked on many servers.
pub(crate) const MOST_AT_ONCE: usize = 8;

/// Opens the queue's own connections.
#[async_trait]
pub trait Connector: Send + Sync {
    async fn connect(&self) -> Result<Arc<dyn RemoteFs>>;
}

/// Copies files in the background. Dropping it stops everything.
pub struct Queue {
    pub(crate) shared: Arc<Shared>,
}

pub(crate) struct Shared {
    items: Mutex<Items>,
    pub(crate) connector: Arc<dyn Connector>,
    /// Woken when there may be something to do.
    pub(crate) work: Notify,
    changes: watch::Sender<u64>,
    pub(crate) closed: CancellationToken,
}

struct Items {
    list: Vec<Item>,
    answers: HashMap<u64, Choice>,
    next_id: u64,
    next_batch: u64,
    at_once: usize,
}

pub(crate) struct NewItem {
    pub(crate) direction: Direction,
    pub(crate) remote: RemotePath,
    pub(crate) local: PathBuf,
    pub(crate) is_folder: bool,
    pub(crate) size: Option<u64>,
}

impl Queue {
    pub fn new(runtime: &Handle, connector: Arc<dyn Connector>, at_once: usize) -> Self {
        let shared = Arc::new(Shared {
            items: Mutex::new(Items {
                list: Vec::new(),
                answers: HashMap::new(),
                next_id: 0,
                next_batch: 0,
                at_once: at_once.clamp(1, MOST_AT_ONCE),
            }),
            connector,
            work: Notify::new(),
            changes: watch::Sender::new(0),
            closed: CancellationToken::new(),
        });
        for index in 0..MOST_AT_ONCE {
            runtime.spawn(work::run(shared.clone(), index));
        }
        Self { shared }
    }

    pub fn download(&self, folder: &RemotePath, entries: &[Entry], into: &std::path::Path) {
        let items = entries.iter().filter_map(|entry| {
            Some(NewItem {
                direction: Direction::Download,
                remote: folder.join(&entry.name).ok()?,
                local: into.join(local_name(&entry.name)),
                is_folder: entry.is_folder(),
                size: entry.size,
            })
        });
        self.shared.add(items.collect());
    }

    /// Files and folders of this computer. Names that aren't Unicode are left out.
    pub fn upload(&self, paths: &[PathBuf], into: &RemotePath) {
        let items = paths.iter().filter_map(|path| {
            let name = path.file_name()?.to_str()?;
            Some(NewItem {
                direction: Direction::Upload,
                remote: into.join(name).ok()?,
                local: path.clone(),
                is_folder: path.is_dir(),
                size: None,
            })
        });
        self.shared.add(items.collect());
    }

    pub fn transfers(&self) -> Vec<Transfer> {
        self.shared.items().list.iter().map(|item| item.shown.clone()).collect()
    }

    /// Changes whenever [`Queue::transfers`] does.
    pub fn changes(&self) -> watch::Receiver<u64> {
        self.shared.changes.subscribe()
    }

    pub fn set_at_once(&self, at_once: usize) {
        self.shared.items().at_once = at_once.clamp(1, MOST_AT_ONCE);
        self.shared.work.notify_waiters();
    }

    pub fn pause(&self, id: TransferId) {
        self.shared.change(id, |item| {
            if item.shown.state.is_active() {
                item.stop.cancel();
                item.shown.state = State::Paused;
            }
        });
    }

    /// Continues a paused transfer, or tries a failed one again.
    pub fn resume(&self, id: TransferId) {
        self.shared.change(id, |item| {
            if matches!(item.shown.state, State::Paused | State::Failed(_)) {
                item.stop = CancellationToken::new();
                item.shown.state = State::Waiting;
            }
        });
        self.shared.work.notify_waiters();
    }

    /// Stops a transfer and takes it off the list. A partial copy is removed.
    pub fn cancel(&self, id: TransferId) {
        let mut items = self.shared.items();
        if let Some(position) = items.list.iter().position(|item| item.shown.id == id) {
            let item = items.list.remove(position);
            item.stop.cancel();
            if item.shown.direction == Direction::Download && item.partial.is_some() {
                let _ = std::fs::remove_file(work::partial_path(&item.shown.local));
            }
        }
        drop(items);
        self.shared.changed();
    }

    /// Answers a transfer whose target exists, or all that were started with it.
    pub fn answer(&self, id: TransferId, choice: Choice, for_all: bool) {
        let mut items = self.shared.items();
        let Some(batch) = items
            .list
            .iter()
            .find(|item| item.shown.id == id)
            .map(|item| item.batch)
        else {
            return;
        };
        if for_all {
            items.answers.insert(batch, choice);
        }
        for item in &mut items.list {
            let is_meant = item.shown.id == id || (for_all && item.batch == batch);
            if is_meant && item.shown.state == State::Asking {
                item.choice = Some(choice);
                item.shown.state = State::Waiting;
            }
        }
        drop(items);
        self.shared.changed();
        self.shared.work.notify_waiters();
    }

    pub fn clear_finished(&self) {
        self.shared.items().list.retain(|item| !item.shown.state.is_over());
        self.shared.changed();
    }
}

impl Drop for Queue {
    fn drop(&mut self) {
        self.shared.closed.cancel();
    }
}

impl Shared {
    fn items(&self) -> MutexGuard<'_, Items> {
        self.items.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn changed(&self) {
        self.changes.send_modify(|count| *count = count.wrapping_add(1));
    }

    fn add(&self, new: Vec<NewItem>) {
        let mut items = self.items();
        let batch = items.next_batch;
        items.next_batch += 1;
        let end = items.list.len();
        items.insert(end, batch, new);
        drop(items);
        self.changed();
        self.work.notify_waiters();
    }

    /// Adds what a folder holds right after it, unless the folder was cancelled meanwhile.
    pub(crate) fn add_inside(&self, folder: TransferId, new: Vec<NewItem>) {
        let mut items = self.items();
        let Some(position) = items.list.iter().position(|item| item.shown.id == folder) else {
            return;
        };
        let batch = items.list[position].batch;
        items.insert(position + 1, batch, new);
        drop(items);
        self.changed();
        self.work.notify_waiters();
    }

    /// Takes the next waiting transfer for the worker with this number.
    pub(crate) fn take(&self, worker: usize) -> Option<Task> {
        let mut items = self.items();
        if worker >= items.at_once {
            return None;
        }
        let Items { list, answers, .. } = &mut *items;
        let item = list.iter_mut().find(|item| item.shown.state == State::Waiting)?;
        item.shown.state = State::Running;
        item.meter = Meter::default();
        let task = Task {
            shown: item.shown.clone(),
            choice: item.choice.or_else(|| answers.get(&item.batch).copied()),
            partial: item.partial.clone(),
            stop: item.stop.clone(),
        };
        drop(items);
        self.changed();
        Some(task)
    }

    pub(crate) fn change(&self, id: TransferId, change: impl FnOnce(&mut Item)) {
        if let Some(item) = self.items().list.iter_mut().find(|item| item.shown.id == id) {
            change(item);
        }
        self.changed();
    }

    /// Ends a run, unless it was paused or cancelled meanwhile.
    pub(crate) fn end(&self, task: &Task, state: State) {
        let mut items = self.items();
        let Items { list, answers, .. } = &mut *items;
        let ended = list.iter_mut().find(|item| item.shown.id == task.shown.id);
        if let Some(item) = ended.filter(|item| item.shown.state == State::Running && !task.stop.is_cancelled()) {
            // The answer for all may have come while this one was still looking at its target.
            let is_answered = state == State::Asking && answers.contains_key(&item.batch);
            item.shown.state = if is_answered { State::Waiting } else { state };
            item.shown.bytes_per_second = 0;
        }
        drop(items);
        self.changed();
    }

    pub(crate) fn progress(&self, id: TransferId, done: u64) {
        self.change(id, |item| {
            item.shown.done = done;
            item.meter.add(Instant::now(), done);
            item.shown.bytes_per_second = item.meter.bytes_per_second();
        });
    }
}

impl Items {
    fn insert(&mut self, position: usize, batch: u64, new: Vec<NewItem>) {
        let first = self.next_id;
        self.next_id += new.len() as u64;
        let made = new.into_iter().zip(first..).map(|(new, id)| Item {
            shown: Transfer {
                id: TransferId(id),
                direction: new.direction,
                remote: new.remote,
                local: new.local,
                is_folder: new.is_folder,
                size: new.size,
                done: 0,
                bytes_per_second: 0,
                state: State::Waiting,
            },
            batch,
            choice: None,
            partial: None,
            meter: Meter::default(),
            stop: CancellationToken::new(),
        });
        self.list.splice(position..position, made);
    }
}

pub(crate) struct Task {
    pub(crate) shown: Transfer,
    pub(crate) choice: Option<Choice>,
    pub(crate) partial: Option<crate::item::Source>,
    pub(crate) stop: CancellationToken,
}
