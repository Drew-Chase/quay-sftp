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

fn open<'a>(
    path: &str,
    app: &TestApp,
    server: &TestServer,
    cx: &'a mut TestAppContext,
) -> (Entity<DocumentPanel>, &'a mut gpui_kit::VisualTestContext) {
    let session = app.session(server, cx);
    let path = RemotePath::new(path);
    let (panel, cx) = cx.add_window_view(|window, cx| DocumentPanel::new(session, path, window, cx));
    wait_until(cx, |cx| {
        panel.read_with(cx, |panel, _| !matches!(panel.content, Content::Loading))
    });
    (panel, cx)
}

#[gpui_kit::test]
fn a_drawing_shows_its_preview_and_can_still_be_edited(cx: &mut TestAppContext) {
    let server = TestServer::sftp();
    let app = TestApp::start(cx);
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="9" height="9"/></svg>"#;
    std::fs::write(server.root.path().join("srv/api/logo.svg"), svg).unwrap();
    let (panel, cx) = open("/srv/api/logo.svg", &app, &server, cx);
    wait_until(cx, |cx| panel.read_with(cx, |panel, _| panel.pages().is_some()));
    let description = panel.read_with(cx, |panel, cx| panel.pages().unwrap().read(cx).description());
    assert_eq!(description, "SVG · 40 × 20");
    panel.update_in(cx, |panel, window, cx| panel.toggle_preview(window, cx));
    panel.read_with(cx, |panel, _| {
        assert!(panel.pages().is_none());
        assert!(matches!(&panel.content, Content::Text { saved, .. } if saved == svg));
    });
}

#[gpui_kit::test]
fn pictures_open_whatever_they_are_called(cx: &mut TestAppContext) {
    let server = TestServer::sftp();
    let app = TestApp::start(cx);
    let icon = include_bytes!("../../../../.design/reference/a-no-dock.png");
    std::fs::write(server.root.path().join("srv/api/upload"), icon).unwrap();
    let (panel, cx) = open("/srv/api/upload", &app, &server, cx);
    let description = panel.read_with(cx, |panel, cx| panel.pages().unwrap().read(cx).description());
    assert!(description.starts_with("PNG"), "{description}");
}

#[gpui_kit::test]
fn markdown_opens_as_an_article(cx: &mut TestAppContext) {
    let server = TestServer::sftp();
    let app = TestApp::start(cx);
    let (panel, cx) = open("/srv/api/README.md", &app, &server, cx);
    panel.read_with(cx, |panel, _| {
        let Content::Text { preview, .. } = &panel.content else {
            panic!("not opened as text")
        };
        assert!(matches!(
            preview,
            Some(Preview {
                is_shown: true,
                look: Look::Article(_)
            })
        ));
    });
}

#[gpui_kit::test]
fn files_of_other_kinds_are_refused(cx: &mut TestAppContext) {
    let server = TestServer::sftp();
    let app = TestApp::start(cx);
    std::fs::write(server.root.path().join("srv/api/data.bin"), [7, 0, 1, 2, 3]).unwrap();
    let (panel, cx) = open("/srv/api/data.bin", &app, &server, cx);
    panel.read_with(cx, |panel, _| assert!(matches!(panel.content, Content::Refused(_))));
}
