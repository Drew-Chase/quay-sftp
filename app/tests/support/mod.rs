mod memory_store;
mod releases;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use gpui_kit::{App, AppContext, Entity, EventEmitter, TestAppContext};
use quay_core::{Auth, Credentials, Profile, Protocol, Secret};
use quay_storage::{SecretStore, Storage};
use tempfile::TempDir;
use testserver::{FtpServer, Security, SshServer, write_sample};

use crate::file_picker::{Choice, FilePicker};
use crate::overlay;
use crate::screens::workspace::register_panels;
use crate::services::Services;
use crate::session::{AskOnScreen, ConnectNews, Session, connect};
use crate::state::AppState;

pub use memory_store::MemoryStore;
pub use releases::{releases, version};

const PATIENCE: Duration = Duration::from_secs(20);

/// The app's state on a folder of its own, away from real settings and secrets.
pub struct TestApp {
    pub state: AppState,
    pub store: MemoryStore,
    pub picker: FakePicker,
    pub folder: TempDir,
}

#[derive(Clone, Default)]
pub struct FakePicker {
    pub answer: Rc<RefCell<Vec<PathBuf>>>,
}

impl FakePicker {
    fn first(&self) -> Choice<PathBuf> {
        let answer = self.answer.borrow().first().cloned();
        Box::pin(async move { answer })
    }
}

impl FilePicker for FakePicker {
    fn choose_uploads(&self) -> Choice<Vec<PathBuf>> {
        let answer = Some(self.answer.borrow().clone()).filter(|files| !files.is_empty());
        Box::pin(async move { answer })
    }

    fn choose_folder(&self, _: &str) -> Choice<PathBuf> {
        self.first()
    }

    fn choose_key(&self) -> Choice<PathBuf> {
        self.first()
    }

    fn choose_ssh_config(&self) -> Choice<PathBuf> {
        self.first()
    }
}

impl TestApp {
    pub fn start(cx: &mut TestAppContext) -> Self {
        Self::start_in(tempfile::tempdir().unwrap(), MemoryStore::default(), cx)
    }

    pub fn start_in(folder: TempDir, store: MemoryStore, cx: &mut TestAppContext) -> Self {
        let picker = FakePicker::default();
        let secrets: Arc<dyn SecretStore> = Arc::new(store.clone());
        let storage = Storage::open_at(folder.path().join("data"), secrets).unwrap();
        let (mut settings, profiles) = (storage.settings(), storage.profiles());
        let downloads = folder.path().join("downloads");
        std::fs::create_dir_all(&downloads).unwrap();
        settings.download_folder = Some(downloads);
        let state = cx.update(|cx| {
            gpui_kit::init(cx);
            quay_ui::init(cx);
            overlay::init(cx);
            register_panels(cx);
            let services = Services::new(storage, Rc::new(picker.clone()), cx.background_executor()).unwrap();
            AppState::new(services, settings, profiles, cx)
        });
        cx.executor().allow_parking();
        cx.run_until_parked();
        Self {
            state,
            store,
            picker,
            folder,
        }
    }

    pub fn restart(self, cx: &mut TestAppContext) -> Self {
        let Self {
            state, store, folder, ..
        } = self;
        drop(state);
        Self::start_in(folder, store, cx)
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    /// Signs in to a server of the tests.
    pub fn session(&self, server: &TestServer, cx: &mut TestAppContext) -> Entity<Session> {
        let services = self.state.services.clone();
        let (profile, credentials) = (server.profile(), credentials());
        let (news, answers) = async_channel::unbounded();
        let handler = Arc::new(AskOnScreen {
            news,
            storage: services.storage().clone(),
        });
        let (connected, ready) = std::sync::mpsc::channel();
        let (to_connect, with) = (profile.clone(), credentials.clone());
        services.network().spawn(async move {
            let connection = connect(&to_connect, &with, handler).await.unwrap();
            let home = connection.fs.home().await.unwrap();
            connected.send((connection, home)).unwrap();
        });
        services.network().spawn(async move {
            while let Ok(news) = answers.recv().await {
                if let ConnectNews::NewServer { answer, .. } = news {
                    let _ = answer.send(true).await;
                }
            }
        });
        let (connection, home) = ready.recv_timeout(PATIENCE).unwrap();
        cx.update(|cx| cx.new(|cx| Session::new(services, profile, credentials, connection, home, 2, cx)))
    }
}

pub fn credentials() -> Credentials {
    Credentials {
        secret: Some(Secret::new("demo")),
    }
}

/// A server on this computer with sample files in a folder of its own.
pub struct TestServer {
    pub root: TempDir,
    pub protocol: Protocol,
    port: u16,
    server: Option<Running>,
    runtime: tokio::runtime::Runtime,
}

#[allow(dead_code)]
enum Running {
    Ssh(Box<SshServer>),
    Ftp(FtpServer),
}

impl TestServer {
    pub fn sftp() -> Self {
        Self::start(Protocol::Sftp)
    }

    pub fn ftp() -> Self {
        Self::start(Protocol::Ftp)
    }

    fn start(protocol: Protocol) -> Self {
        let root = tempfile::tempdir().unwrap();
        write_sample(root.path()).unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let folder = root.path().to_owned();
        let (server, port) = runtime.block_on(async {
            match protocol {
                Protocol::Sftp => {
                    let server = SshServer::start(folder, 0).await.unwrap();
                    let port = server.port();
                    (Running::Ssh(Box::new(server)), port)
                }
                _ => {
                    let server = FtpServer::start(folder, 0, Security::None).await.unwrap();
                    let port = server.port();
                    (Running::Ftp(server), port)
                }
            }
        });
        Self {
            root,
            protocol,
            port,
            server: Some(server),
            runtime,
        }
    }

    pub fn profile(&self) -> Profile {
        let mut profile = Profile::new(self.protocol, "127.0.0.1", "demo");
        profile.port = self.port;
        profile.auth = Auth::Password;
        profile
    }

    /// Ends every connection, as when the server is switched off.
    pub fn stop(&mut self) {
        let _inside = self.runtime.enter();
        self.server = None;
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn record_events<T, E>(entity: &Entity<T>, cx: &mut TestAppContext) -> Rc<RefCell<Vec<E>>>
where
    T: EventEmitter<E> + 'static,
    E: Clone + 'static,
{
    let events = Rc::new(RefCell::new(Vec::new()));
    let recorded = Rc::clone(&events);
    cx.update(|cx: &mut App| {
        cx.subscribe(entity, move |_, event: &E, _| recorded.borrow_mut().push(event.clone()))
            .detach();
    });
    events
}

pub fn wait(duration: Duration, cx: &mut TestAppContext) {
    cx.executor().advance_clock(duration);
    cx.run_until_parked();
}

pub fn wait_until(cx: &mut TestAppContext, mut is_done: impl FnMut(&mut TestAppContext) -> bool) {
    let deadline = Instant::now() + PATIENCE;
    loop {
        cx.run_until_parked();
        if is_done(cx) {
            return;
        }
        assert!(Instant::now() < deadline, "nothing happened in time");
        thread::sleep(Duration::from_millis(2));
    }
}
