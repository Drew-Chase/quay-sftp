//! Copies files to and from a real SSH server on this computer.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use quay_core::{Credentials, Profile, Protocol, RemoteFs, RemotePath, Result, Secret};
use quay_sftp::SftpConnection;
use quay_transfer::{Choice, Connector, Queue, State, Transfer};
use tempfile::TempDir;
use testserver::{Answers, PASSWORD, SshServer, USER, write_sample};
use tokio::runtime::Handle;
use tokio::time::timeout;

struct Connect {
    profile: Profile,
    count: AtomicUsize,
}

#[async_trait]
impl Connector for Connect {
    async fn connect(&self) -> Result<Arc<dyn RemoteFs>> {
        self.count.fetch_add(1, Ordering::Relaxed);
        let credentials = Credentials {
            secret: Some(Secret::new(PASSWORD)),
        };
        let connection = SftpConnection::connect(&self.profile, &credentials, Arc::new(Answers::default())).await?;
        Ok(Arc::new(connection))
    }
}

struct Setup {
    root: TempDir,
    local: TempDir,
    server: SshServer,
    connect: Arc<Connect>,
    queue: Queue,
}

async fn set_up() -> Setup {
    let (root, local) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    write_sample(root.path()).unwrap();
    let server = SshServer::start(root.path().to_owned(), 0).await.unwrap();
    let mut profile = Profile::new(Protocol::Sftp, "127.0.0.1", USER);
    profile.port = server.port();
    let connect = Arc::new(Connect {
        profile,
        count: AtomicUsize::new(0),
    });
    let queue = Queue::new(&Handle::current(), connect.clone(), 3);
    Setup {
        root,
        local,
        server,
        connect,
        queue,
    }
}

impl Setup {
    async fn until(&self, is_reached: impl Fn(&[Transfer]) -> bool) -> Vec<Transfer> {
        let mut changes = self.queue.changes();
        let waiting = async {
            loop {
                let transfers = self.queue.transfers();
                if is_reached(&transfers) {
                    return transfers;
                }
                changes.changed().await.unwrap();
            }
        };
        timeout(Duration::from_secs(30), waiting)
            .await
            .unwrap_or_else(|_| panic!("stuck at {:?}", self.queue.transfers()))
    }

    async fn download(&self, folder: &str, name: &str) {
        let folder = RemotePath::new(folder);
        let fs = self.connect.connect().await.unwrap();
        let entry = fs.entry(&folder.join(name).unwrap()).await.unwrap();
        self.queue.download(&folder, &[entry], self.local.path());
    }
}

fn all_over(transfers: &[Transfer]) -> bool {
    !transfers.is_empty() && transfers.iter().all(|transfer| transfer.state.is_over())
}

fn same(one: &Path, two: &Path) -> bool {
    fs::read(one).unwrap() == fs::read(two).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_goes_down_and_up_again() {
    let setup = set_up().await;
    setup.download("/srv", "api").await;
    let done = setup.until(all_over).await;
    assert!(done.iter().all(|transfer| transfer.state == State::Done), "{done:?}");
    let (here, there) = (setup.local.path().join("api"), setup.root.path().join("srv/api"));
    assert!(same(&here.join("backup.tar.gz"), &there.join("backup.tar.gz")));
    assert!(same(&here.join("src/router.js"), &there.join("src/router.js")));
    let dated = |path: &Path| fs::metadata(path).unwrap().modified().unwrap();
    let gap = dated(&there.join("deploy.sh")).duration_since(dated(&here.join("deploy.sh")));
    assert!(gap.unwrap() < Duration::from_secs(1), "the date is kept");

    setup.queue.clear_finished();
    setup.queue.upload(&[here], &RemotePath::new("/var"));
    let done = setup.until(all_over).await;
    assert!(done.iter().all(|transfer| transfer.state == State::Done), "{done:?}");
    assert!(same(
        &setup.root.path().join("var/api/backup.tar.gz"),
        &there.join("backup.tar.gz")
    ));
    assert!(!setup.root.path().join("var/api/backup.tar.gz.quay-part").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_replaced_without_an_answer() {
    let setup = set_up().await;
    let target = setup.local.path().join("README.md");
    fs::write(&target, "mine").unwrap();
    setup.download("/srv/api", "README.md").await;
    let asking = setup.until(|transfers| transfers[0].state == State::Asking).await;
    assert_eq!(fs::read_to_string(&target).unwrap(), "mine");
    setup.queue.answer(asking[0].id, Choice::KeepBoth, false);
    setup.until(all_over).await;
    assert_eq!(fs::read_to_string(&target).unwrap(), "mine");
    let second = setup.local.path().join("README (1).md");
    assert!(same(&second, &setup.root.path().join("srv/api/README.md")));

    setup.queue.clear_finished();
    setup.queue.upload(&[target], &RemotePath::new("/srv/api"));
    let asking = setup.until(|transfers| transfers[0].state == State::Asking).await;
    setup.queue.answer(asking[0].id, Choice::Replace, false);
    setup.until(all_over).await;
    assert_eq!(
        fs::read_to_string(setup.root.path().join("srv/api/README.md")).unwrap(),
        "mine"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn one_answer_can_serve_the_whole_batch() {
    let setup = set_up().await;
    fs::create_dir(setup.local.path().join("src")).unwrap();
    for name in ["router.js", "db.js"] {
        fs::write(setup.local.path().join("src").join(name), "mine").unwrap();
    }
    setup.download("/srv/api", "src").await;
    let asks = |transfer: &Transfer| transfer.state == State::Asking;
    let asking = setup.until(|transfers| transfers.iter().any(asks)).await;
    let first = asking.iter().find(|transfer| asks(transfer)).unwrap();
    setup.queue.answer(first.id, Choice::Skip, true);
    let done = setup.until(all_over).await;
    assert_eq!(
        done.iter().filter(|transfer| transfer.state == State::Skipped).count(),
        2
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_paused_download_continues_where_it_stopped() {
    let setup = set_up().await;
    setup.download("/srv/api", "backup.tar.gz").await;
    let running = setup.until(|transfers| transfers[0].done > 1_000_000).await;
    setup.queue.pause(running[0].id);
    tokio::time::sleep(Duration::from_millis(200)).await;
    let paused = setup.queue.transfers();
    assert_eq!(paused[0].state, State::Paused);
    let part = setup.local.path().join("backup.tar.gz.quay-part");
    assert!(fs::metadata(&part).unwrap().len() >= 1_000_000);
    assert!(!setup.local.path().join("backup.tar.gz").exists());
    setup.queue.resume(paused[0].id);
    let done = setup.until(all_over).await;
    assert_eq!(done[0].state, State::Done);
    let (here, there) = (setup.local.path(), setup.root.path().join("srv/api"));
    assert!(same(&here.join("backup.tar.gz"), &there.join("backup.tar.gz")));
    assert!(!part.exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn cancelling_leaves_nothing_behind() {
    let setup = set_up().await;
    setup.download("/srv/api", "backup.tar.gz").await;
    let running = setup.until(|transfers| transfers[0].done > 0).await;
    setup.queue.cancel(running[0].id);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(setup.queue.transfers().is_empty());
    assert_eq!(fs::read_dir(setup.local.path()).unwrap().count(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lost_server_is_tried_again_and_then_reported() {
    let setup = set_up().await;
    setup.download("/srv/api", "backup.tar.gz").await;
    setup.until(|transfers| transfers[0].done > 0).await;
    let before = setup.connect.count.load(Ordering::Relaxed);
    drop(setup.server);
    let mut changes = setup.queue.changes();
    while !all_over(&setup.queue.transfers()) {
        timeout(Duration::from_secs(20), changes.changed())
            .await
            .unwrap()
            .unwrap();
    }
    assert!(matches!(setup.queue.transfers()[0].state, State::Failed(_)));
    assert_eq!(setup.connect.count.load(Ordering::Relaxed), before + 2);
}
