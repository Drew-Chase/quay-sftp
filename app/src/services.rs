use std::path::PathBuf;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Context, Poll};

use gpui_kit::BackgroundExecutor;
use quay_core::{Error, Result};
use quay_storage::Storage;
use tokio::runtime::{Builder, Handle, Runtime};
use tokio::task::JoinHandle;

use crate::file_picker::FilePicker;
use crate::worker::{Reply, Worker};

/// What the screens need from outside: saved data, the network and file dialogs.
#[derive(Clone)]
pub struct Services {
    storage: Arc<Storage>,
    writer: Worker<Arc<Storage>>,
    network: Arc<Network>,
    pub picker: Rc<dyn FilePicker>,
}

struct Network(Option<Runtime>);

impl Drop for Network {
    fn drop(&mut self) {
        if let Some(runtime) = self.0.take() {
            runtime.shutdown_background();
        }
    }
}

impl Services {
    pub fn new(storage: Storage, picker: Rc<dyn FilePicker>, executor: &BackgroundExecutor) -> std::io::Result<Self> {
        let storage = Arc::new(storage);
        let runtime = Builder::new_multi_thread()
            .enable_all()
            .thread_name("network")
            .build()?;
        Ok(Self {
            writer: Worker::new(storage.clone(), executor),
            storage,
            network: Arc::new(Network(Some(runtime))),
            picker,
        })
    }

    pub fn storage(&self) -> &Arc<Storage> {
        &self.storage
    }

    /// Runs one job after the other, so that later writes win.
    pub fn with_storage<T: Send + 'static>(&self, job: impl FnOnce(&Storage) -> T + Send + 'static) -> Reply<T> {
        self.writer.run(move |storage| job(storage))
    }

    pub fn network(&self) -> &Handle {
        let runtime = self.network.0.as_ref();
        runtime.expect("the runtime lives as long as the services").handle()
    }

    /// Runs network or file work away from the UI. Dropping the answer stops the work.
    pub fn run<T: Send + 'static>(&self, work: impl Future<Output = Result<T>> + Send + 'static) -> Running<T> {
        Running(self.network().spawn(work))
    }
}

pub struct Running<T>(JoinHandle<Result<T>>);

impl<T> Drop for Running<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl<T> Future for Running<T> {
    type Output = Result<T>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        Pin::new(&mut self.0).poll(context).map(|joined| {
            joined.unwrap_or_else(|error| {
                tracing::error!("background work stopped: {error}");
                Err(Error::Server("Quay ran into an internal problem".to_owned()))
            })
        })
    }
}

/// Where downloads go when the settings name no folder.
pub fn usual_download_folder() -> Option<PathBuf> {
    let folders = directories::UserDirs::new()?;
    let downloads = folders.download_dir().map(PathBuf::from);
    Some(downloads.unwrap_or_else(|| folders.home_dir().to_owned()))
}
