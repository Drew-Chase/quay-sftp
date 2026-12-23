use gpui_kit::TestAppContext;
use quay_core::RemotePath;

use super::*;
use crate::support::{TestApp, TestServer, record_events, wait_until};

const API: &str = "/srv/api";

fn entries(session: &gpui_kit::Entity<Session>, folder: &str, cx: &mut TestAppContext) -> Vec<Entry> {
    let listing = session.read_with(cx, |session, _| session.list(&RemotePath::new(folder)));
    cx.foreground_executor().block_test(listing).unwrap()
}

fn copies_files_both_ways(server: TestServer, cx: &mut TestAppContext) {
    let app = TestApp::start(cx);
    let session = app.session(&server, cx);
    let events = record_events(&session, cx);
    let api = RemotePath::new(API);
    let source = entries(&session, API, cx);
    let source: Vec<_> = source.into_iter().filter(|entry| entry.name == "src").collect();
    let into = app.folder.path().join("downloads");
    session.read_with(cx, |session, _| session.download(&api, &source, &into));
    wait_until(cx, |_| {
        into.join("src/db.js").exists() && into.join("src/router.js").exists()
    });
    wait_until(cx, |cx| {
        session.read_with(cx, |session, _| session.active_transfers() == 0)
    });
    assert!(
        events
            .borrow()
            .iter()
            .any(|event| matches!(event, SessionEvent::LocalChanged(_)))
    );

    let upload = app.folder.path().join("notes.txt");
    std::fs::write(&upload, "hello").unwrap();
    session.read_with(cx, |session, _| session.upload(std::slice::from_ref(&upload), &api));
    wait_until(cx, |_| {
        events.borrow().contains(&SessionEvent::RemoteChanged(api.clone()))
    });
    assert_eq!(
        std::fs::read_to_string(server.root.path().join("srv/api/notes.txt")).unwrap(),
        "hello"
    );

    session.read_with(cx, |session, _| session.upload(&[upload], &api));
    let asks = |event: &SessionEvent| matches!(event, SessionEvent::TransferAsks(_));
    wait_until(cx, |_| events.borrow().iter().any(asks));
}

#[gpui_kit::test]
fn sftp_copies_files_both_ways(cx: &mut TestAppContext) {
    copies_files_both_ways(TestServer::sftp(), cx);
}

#[gpui_kit::test]
fn ftp_copies_files_both_ways(cx: &mut TestAppContext) {
    copies_files_both_ways(TestServer::ftp(), cx);
}

#[gpui_kit::test]
fn a_lost_connection_is_noticed(cx: &mut TestAppContext) {
    let mut server = TestServer::sftp();
    let app = TestApp::start(cx);
    let session = app.session(&server, cx);
    let events = record_events(&session, cx);
    server.stop();
    let listing = session.read_with(cx, |session, _| session.list(&RemotePath::new(API)));
    let error = cx.foreground_executor().block_test(listing).unwrap_err();
    session.update(cx, |session, cx| session.heard(&error, cx));
    wait_until(cx, |_| events.borrow().contains(&SessionEvent::Lost));
    session.read_with(cx, |session, _| assert!(session.is_lost()));
}
