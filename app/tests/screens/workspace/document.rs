use gpui_kit::TestAppContext;

use super::*;
use crate::overlay;
use crate::support::{TestApp, TestServer, wait_until};

#[gpui_kit::test]
fn a_change_on_the_server_is_not_overwritten_unasked(cx: &mut TestAppContext) {
    let server = TestServer::sftp();
    let app = TestApp::start(cx);
    let session = app.session(&server, cx);
    let on_server = server.root.path().join("srv/api/server.js");
    let path = RemotePath::new("/srv/api/server.js");
    let (panel, cx) = cx.add_window_view(|window, cx| DocumentPanel::new(session, path, window, cx));
    wait_until(cx, |cx| {
        panel.read_with(cx, |panel, _| matches!(panel.content, Content::Text { .. }))
    });

    let write = |text: &'static str, cx: &mut gpui_kit::VisualTestContext| {
        panel.update_in(cx, |panel, window, cx| {
            let Content::Text { editor, .. } = &panel.content else {
                panic!()
            };
            editor.clone().update(cx, |editor, cx| {
                editor.set_value("", window, cx);
                editor.insert(text, window, cx);
            });
        });
        cx.run_until_parked();
        assert!(panel.read_with(cx, |panel, _| panel.is_changed()));
        panel.update_in(cx, |panel, window, cx| panel.save(window, cx));
        wait_until(cx, |cx| panel.read_with(cx, |panel, _| panel.saving.is_none()));
    };
    write("first", cx);
    assert_eq!(std::fs::read_to_string(&on_server).unwrap(), "first");
    assert!(!panel.read_with(cx, |panel, _| panel.is_changed()));

    std::fs::write(&on_server, "someone else's work").unwrap();
    write("second", cx);
    assert_eq!(std::fs::read_to_string(&on_server).unwrap(), "someone else's work");
    assert!(panel.read_with(cx, |panel, _| panel.is_changed()));
    assert!(cx.update(|_, cx| overlay::is_open(cx)));

    panel.update_in(cx, |panel, window, cx| panel.write(true, false, window, cx));
    wait_until(cx, |cx| panel.read_with(cx, |panel, _| panel.saving.is_none()));
    assert_eq!(std::fs::read_to_string(&on_server).unwrap(), "second");
}
