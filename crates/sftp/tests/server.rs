//! Against a real SSH server on this computer.

use std::sync::Arc;
use std::time::Duration;

use quay_core::{Auth, Credentials, Error, Permissions, Profile, Protocol, RemoteFs, RemotePath, Secret};
use quay_sftp::{SftpConnection, ShellEvent, ShellInput};
use tempfile::TempDir;
use testserver::{Answers, CAREFUL_USER, CODE, PASSWORD, SshServer, USER, check_remote_fs, write_sample};

async fn serve() -> (TempDir, SshServer, Profile) {
    let root = tempfile::tempdir().unwrap();
    write_sample(root.path()).unwrap();
    let server = SshServer::start(root.path().to_owned(), 0).await.unwrap();
    let mut profile = Profile::new(Protocol::Sftp, "127.0.0.1", USER);
    profile.port = server.port();
    (root, server, profile)
}

fn password(text: &str) -> Credentials {
    Credentials {
        secret: Some(Secret::new(text)),
    }
}

async fn connect(profile: &Profile) -> SftpConnection {
    SftpConnection::connect(profile, &password(PASSWORD), Arc::new(Answers::default()))
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn it_keeps_the_promises_of_every_protocol() {
    let (_root, _server, profile) = serve().await;
    check_remote_fs(&connect(&profile).await).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn listings_name_the_owner_and_permissions() {
    let (_root, _server, profile) = serve().await;
    let connection = connect(&profile).await;
    let path = RemotePath::new("/srv/api/.env");
    let entry = connection.entry(&path).await.unwrap();
    assert_eq!(entry.owner.as_deref(), Some("deploy"));
    assert!(entry.permissions.unwrap().is_private());
    connection
        .set_permissions(&path, Permissions::from_mode(0o640))
        .await
        .unwrap();
    assert_eq!(
        connection.entry(&path).await.unwrap().permissions.unwrap().octal(),
        "640"
    );
    assert_eq!(connection.home().await.unwrap().as_str(), "/srv/api");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_key_stops_before_the_password_is_sent() {
    let (_root, server, profile) = serve().await;
    let answers = Arc::new(Answers {
        refuses: true,
        ..Answers::default()
    });
    let outcome = SftpConnection::connect(&profile, &password(PASSWORD), answers.clone()).await;
    assert!(matches!(outcome.err(), Some(Error::Untrusted)));
    assert_eq!(answers.identities.lock().unwrap()[0].fingerprint, server.fingerprint());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_password_is_reported() {
    let (_root, _server, profile) = serve().await;
    let outcome = SftpConnection::connect(&profile, &password("wrong"), Arc::new(Answers::default())).await;
    assert!(matches!(outcome.err(), Some(Error::SignIn(_))));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_code_is_asked_for_after_the_password() {
    let (_root, _server, mut profile) = serve().await;
    profile.user = CAREFUL_USER.to_owned();
    let answers = Arc::new(Answers {
        code: Some(CODE),
        ..Answers::default()
    });
    let connection = SftpConnection::connect(&profile, &password(PASSWORD), answers)
        .await
        .unwrap();
    connection.check().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_with_a_passphrase_signs_in() {
    let (root, server, mut profile) = serve().await;
    let file = root.path().join("id_ed25519");
    server.write_client_key(&file, Some("open sesame")).unwrap();
    profile.auth = Auth::Key { file };
    let answers = || Arc::new(Answers::default());
    let outcome = SftpConnection::connect(&profile, &password("wrong"), answers()).await;
    assert!(matches!(outcome.err(), Some(Error::Key(_))));
    let connection = SftpConnection::connect(&profile, &password("open sesame"), answers())
        .await
        .unwrap();
    connection.check().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lost_connection_is_noticed() {
    let (_root, server, profile) = serve().await;
    let connection = connect(&profile).await;
    drop(server);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(matches!(connection.check().await, Err(Error::Disconnected)));
    let listed = connection.list(&RemotePath::root()).await;
    assert!(matches!(listed, Err(Error::Disconnected)), "{listed:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_shell_runs_and_ends() {
    let (_root, _server, profile) = serve().await;
    let connection = connect(&profile).await;
    let mut shell = connection.shell(80, 24).await.unwrap();
    shell.input.send(ShellInput::Resize { columns: 100, rows: 30 }).unwrap();
    shell.input.send(ShellInput::Bytes(b"size\rexit\r".to_vec())).unwrap();
    let mut output = Vec::new();
    let code = loop {
        match shell.events.recv().await.unwrap() {
            ShellEvent::Output(bytes) => output.extend(bytes),
            ShellEvent::Ended(code) => break code,
        }
    };
    assert_eq!(code, Some(0));
    let output = String::from_utf8_lossy(&output);
    assert!(
        output.starts_with("Welcome"),
        "text from before the shell was confirmed is kept"
    );
    assert!(output.contains("100 columns, 30 rows"));
}
