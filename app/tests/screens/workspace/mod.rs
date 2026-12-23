use gpui_kit::{TestAppContext, VisualTestContext};

use super::*;
use crate::support::{TestApp, TestServer, wait_until};

fn open<'a>(
    app: &TestApp,
    server: &TestServer,
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    let session = app.session(server, cx);
    let state = app.state.clone();
    let (workspace, cx) = cx.add_window_view(|window, cx| Workspace::new(state, session, window, cx));
    wait_until(cx, |cx| {
        workspace.read_with(cx, |workspace, cx| {
            let files = workspace.active_files();
            files.is_some_and(|files| files.read(cx).listing().total() > 0)
        })
    });
    (workspace, cx)
}

#[gpui_kit::test]
fn chosen_files_are_uploaded_to_the_open_folder(cx: &mut TestAppContext) {
    let server = TestServer::sftp();
    let app = TestApp::start(cx);
    let file = app.path("notes.txt");
    std::fs::write(&file, "hello").unwrap();
    app.picker.answer.borrow_mut().push(file);
    let (workspace, cx) = open(&app, &server, cx);
    let files = workspace
        .read_with(cx, |workspace, _| workspace.active_files())
        .unwrap();
    files.update_in(cx, FilesPanel::upload_files);
    let arrived = server.root.path().join("srv/api/notes.txt");
    wait_until(cx, |_| {
        std::fs::read_to_string(&arrived).is_ok_and(|text| text == "hello")
    });
}

#[gpui_kit::test]
fn panels_come_and_go(cx: &mut TestAppContext) {
    let server = TestServer::sftp();
    let app = TestApp::start(cx);
    let (workspace, cx) = open(&app, &server, cx);
    let slots = |cx: &mut VisualTestContext| -> Vec<Slot> {
        cx.run_until_parked();
        workspace.read_with(cx, |workspace, _| workspace.arrangement.slots().collect())
    };
    assert_eq!(slots(cx), [Slot::Places, Slot::Files(0)]);

    let path = RemotePath::new("/srv/api/server.js");
    workspace.update_in(cx, |workspace, window, cx| workspace.open_file(&path, window, cx));
    workspace.update_in(cx, |workspace, window, cx| workspace.open_file(&path, window, cx));
    let document = Slot::Document(1);
    assert_eq!(slots(cx), [Slot::Places, Slot::Files(0), document]);

    workspace.update_in(cx, |workspace, window, cx| workspace.toggle_terminals(window, cx));
    let terminal = Slot::Terminal(2);
    assert_eq!(slots(cx), [Slot::Places, Slot::Files(0), terminal, document]);
    workspace.update_in(cx, |workspace, window, cx| workspace.toggle_terminals(window, cx));
    assert!(!slots(cx).contains(&terminal));
    workspace.update_in(cx, |workspace, window, cx| workspace.toggle_terminals(window, cx));
    assert!(slots(cx).contains(&terminal), "the same shell comes back");

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.use_preset(Preset::FilesOnly, window, cx)
    });
    assert!(slots(cx).contains(&document), "open files stay");
    workspace.update_in(cx, |workspace, window, cx| workspace.close(document, window, cx));
    assert_eq!(slots(cx), [Slot::Places, Slot::Files(0)]);

    // The last folder tab can't be closed.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.focused = Some(Slot::Files(0));
        workspace.close_focused(window, cx);
    });
    assert_eq!(slots(cx), [Slot::Places, Slot::Files(0)]);
}
