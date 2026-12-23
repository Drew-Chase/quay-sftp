use std::path::PathBuf;
use std::time::SystemTime;

use quay_core::RemotePath;
use tokio_util::sync::CancellationToken;

use crate::meter::Meter;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TransferId(pub(crate) u64);

impl TransferId {
    /// A number that no other transfer of the same queue has.
    pub fn number(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Download,
    Upload,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Waiting,
    Running,
    Paused,
    /// The target exists. [`Queue::answer`](crate::Queue::answer) decides what happens.
    Asking,
    Done,
    Skipped,
    Failed(String),
}

impl State {
    pub fn is_over(&self) -> bool {
        matches!(self, Self::Done | Self::Skipped | Self::Failed(_))
    }

    /// Whether it is running or will run without anyone doing something.
    pub fn is_active(&self) -> bool {
        matches!(self, Self::Waiting | Self::Running)
    }
}

/// What to do with a target that exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Replace,
    KeepBoth,
    Skip,
}

/// One file or folder in the queue, as shown to the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transfer {
    pub id: TransferId,
    pub direction: Direction,
    pub remote: RemotePath,
    pub local: PathBuf,
    pub is_folder: bool,
    pub size: Option<u64>,
    pub done: u64,
    pub bytes_per_second: u64,
    pub state: State,
}

impl Transfer {
    pub fn name(&self) -> String {
        match self.direction {
            Direction::Download => self.remote.name().to_owned(),
            Direction::Upload => self
                .local
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
        }
    }

    /// From 0 to 1. Empty files count as complete once they are done.
    pub fn progress(&self) -> f32 {
        match (self.size, &self.state) {
            (_, State::Done) => 1.,
            (Some(size), _) if size > 0 => (self.done as f64 / size as f64).clamp(0., 1.) as f32,
            _ => 0.,
        }
    }
}

/// How the source looked when copying started. A partial copy is only continued while this stays the same.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Source {
    pub(crate) size: Option<u64>,
    pub(crate) modified: Option<SystemTime>,
}

pub(crate) struct Item {
    pub(crate) shown: Transfer,
    /// Everything that was added together shares an answer for all.
    pub(crate) batch: u64,
    pub(crate) choice: Option<Choice>,
    pub(crate) partial: Option<Source>,
    pub(crate) meter: Meter,
    pub(crate) stop: CancellationToken,
}
