use gpui_kit::{MouseButton, TestAppContext, VisualTestContext};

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

#[gpui_kit::test]
fn mouse_buttons_go_through_the_visited_folders(cx: &mut TestAppContext) {
    let server = TestServer::sftp();
    let app = TestApp::start(cx);
    let (workspace, cx) = open(&app, &server, cx);
    let path = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        workspace.read_with(cx, |workspace, cx| {
            workspace.active_files().unwrap().read(cx).path().to_string()
        })
    };
    let press = |button: MouseButton, cx: &mut VisualTestContext| {
        let inside = gpui_kit::point(gpui_kit::px(700.), gpui_kit::px(400.));
        cx.simulate_mouse_down(inside, button, gpui_kit::Modifiers::default());
        cx.simulate_mouse_up(inside, button, gpui_kit::Modifiers::default());
    };
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.go_to(RemotePath::new("/srv/api/src"), window, cx)
    });
    assert_eq!(path(cx), "/srv/api/src");
    press(crate::commands::BACK_BUTTON, cx);
    assert_eq!(path(cx), "/srv/api");
    press(crate::commands::FORWARD_BUTTON, cx);
    assert_eq!(path(cx), "/srv/api/src");
}

#[gpui_kit::test]
fn the_keyboard_reaches_every_panel(cx: &mut TestAppContext) {
    let server = TestServer::sftp();
    let app = TestApp::start(cx);
    let (workspace, cx) = open(&app, &server, cx);
    let path = RemotePath::new("/srv/api/server.js");
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.show(Slot::Transfers, window, cx);
        workspace.open_file(&path, window, cx);
    });
    cx.run_until_parked();
    let shown: Vec<_> = workspace.read_with(cx, |workspace, _| workspace.arrangement.shown().collect());
    assert_eq!(shown.len(), 4);
    let mut visited = Vec::new();
    for _ in 0..shown.len() {
        workspace.update_in(cx, |workspace, window, cx| workspace.step_panel(true, window, cx));
        cx.run_until_parked();
        let holds_focus = workspace.update_in(cx, |workspace, window, cx| {
            let slot = workspace.focused.unwrap();
            let panel = workspace.panels[&slot].view.focus_handle(cx);
            (slot, panel.contains_focused(window, cx))
        });
        assert!(holds_focus.1, "{:?} did not get the focus", holds_focus.0);
        visited.push(holds_focus.0);
    }
    assert!(shown.iter().all(|slot| visited.contains(slot)));

    workspace.update_in(cx, |workspace, window, cx| {
        let home = workspace.session.read(cx).home().clone();
        workspace.open_tab(Slot::Files(0), home, window, cx);
    });
    let first = workspace.read_with(cx, |workspace, _| workspace.focused.unwrap_or(workspace.active_files));
    workspace.update_in(cx, |workspace, window, cx| workspace.step_tab(true, window, cx));
    cx.run_until_parked();
    let second = workspace.read_with(cx, |workspace, _| workspace.active_files);
    assert_ne!(first, second);
}
