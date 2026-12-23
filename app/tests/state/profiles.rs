use std::path::Path;

use gpui_kit::TestAppContext;
use quay_core::Protocol;

use super::*;
use crate::support::{TestApp, wait_until};

fn all_text(folder: &Path) -> String {
    let entries = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    let texts = entries.map(|path| match path.is_dir() {
        true => all_text(&path),
        false => std::fs::read_to_string(&path).unwrap_or_default(),
    });
    texts.collect()
}

#[gpui_kit::test]
fn passwords_go_to_the_secret_store_only(cx: &mut TestAppContext) {
    let app = TestApp::start(cx);
    let profile = Profile::new(Protocol::Sftp, "files.example.com", "me");
    let id = profile.id;
    app.state.profiles.update(cx, |profiles, cx| {
        profiles.save(profile, cx);
        profiles.save_password(id, Secret::new("open sesame"), cx);
    });
    let store = app.store.clone();
    wait_until(cx, |_| store.values() == ["open sesame"]);
    let text = all_text(&app.path("data"));
    assert!(text.contains("files.example.com") && !text.contains("open sesame"));

    let app = app.restart(cx);
    app.state
        .profiles
        .read_with(cx, |profiles, _| assert!(profiles.find(id).is_some()));
    app.state.profiles.update(cx, |profiles, cx| profiles.remove(id, cx));
    wait_until(cx, |_| store.values().is_empty());
}
