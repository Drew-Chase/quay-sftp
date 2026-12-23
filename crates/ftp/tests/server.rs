//! Against real FTP and FTPS servers on this computer.

use std::sync::Arc;
use std::time::Duration;

use quay_core::{Credentials, Error, IdentityKind, Profile, Protocol, RemoteFs, RemotePath, Secret};
use quay_ftp::FtpConnection;
use tempfile::TempDir;
use testserver::{Answers, FtpServer, PASSWORD, Security, USER, check_remote_fs, write_sample};

async fn serve(protocol: Protocol) -> (TempDir, FtpServer, Profile) {
    let root = tempfile::tempdir().unwrap();
    write_sample(root.path()).unwrap();
    let security = if protocol.is_encrypted() {
        Security::Tls
    } else {
        Security::None
    };
    let server = FtpServer::start(root.path().to_owned(), 0, security).await.unwrap();
    let mut profile = Profile::new(protocol, "localhost", USER);
    "127.0.0.1".clone_into(&mut profile.host);
    profile.port = server.port();
    (root, server, profile)
}

fn password(text: &str) -> Credentials {
    Credentials {
        secret: Some(Secret::new(text)),
    }
}

async fn connect(profile: &Profile) -> FtpConnection {
    FtpConnection::connect(profile, &password(PASSWORD), Arc::new(Answers::default()))
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn ftp_keeps_the_promises_of_every_protocol() {
    let (_root, _server, profile) = serve(Protocol::Ftp).await;
    check_remote_fs(&connect(&profile).await).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ftps_keeps_the_promises_of_every_protocol() {
    let (_root, _server, profile) = serve(Protocol::Ftps).await;
    check_remote_fs(&connect(&profile).await).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unknown_certificate_needs_consent() {
    let (_root, _server, profile) = serve(Protocol::Ftps).await;
    let answers = Arc::new(Answers {
        refuses: true,
        ..Answers::default()
    });
    let outcome = FtpConnection::connect(&profile, &password(PASSWORD), answers.clone()).await;
    assert!(matches!(outcome.err(), Some(Error::Untrusted)));
    let identities = answers.identities.lock().unwrap();
    assert!(matches!(identities[0].kind, IdentityKind::Certificate { .. }));
    assert!(identities[0].fingerprint.starts_with("SHA256:"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_without_encryption_is_refused_for_ftps() {
    let (_root, _server, mut profile) = serve(Protocol::Ftp).await;
    profile.protocol = Protocol::Ftps;
    let outcome = FtpConnection::connect(&profile, &password(PASSWORD), Arc::new(Answers::default())).await;
    assert!(outcome.is_err(), "it must never fall back to plain FTP");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_password_is_reported() {
    let (_root, _server, profile) = serve(Protocol::Ftp).await;
    let outcome = FtpConnection::connect(&profile, &password("wrong"), Arc::new(Answers::default())).await;
    assert!(matches!(outcome.err(), Some(Error::SignIn(_))));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cancelled_download_does_not_disturb_the_next_action() {
    let (_root, _server, profile) = serve(Protocol::Ftp).await;
    let connection = connect(&profile).await;
    let (mut writer, _reader) = tokio::io::duplex(1024);
    let path = RemotePath::new("/srv/api/backup.tar.gz");
    let download = connection.download(&path, 0, &mut writer);
    assert!(
        tokio::time::timeout(Duration::from_millis(300), download)
            .await
            .is_err()
    );
    assert!(!connection.list(&RemotePath::root()).await.unwrap().is_empty());
}
