use gpui_kit::{Empty, TestAppContext, VisualTestContext};

use super::*;
use crate::support::{TestApp, wait_until};

const CONFIG: &str = "Host web\n HostName web.example.com\n User deploy\nHost inner\n ProxyJump web\n\
                      Host known\n User deploy\nHost github.com\n User git\n";

fn dialog(app: &TestApp, cx: &mut TestAppContext) -> gpui_kit::Entity<ImportDialog> {
    std::fs::write(app.path("config"), CONFIG).unwrap();
    let reader = Reader {
        home: app.path("home"),
        user: "me".to_owned(),
    };
    let servers = read_ssh_config(&app.path("config"), &reader).unwrap();
    let state = app.state.clone();
    cx.update(|cx| {
        let saved = Profile::new(Protocol::Sftp, "KNOWN", "deploy");
        state.profiles.update(cx, |profiles, cx| profiles.save(saved, cx));
        let saved = state.profiles.read(cx).all().to_vec();
        let offers = servers.into_iter().map(|server| Offer::new(server, &saved)).collect();
        cx.new(|_| ImportDialog { state, reader, offers })
    })
}

#[gpui_kit::test]
fn only_new_servers_within_reach_are_imported(cx: &mut TestAppContext) {
    let app = TestApp::start(cx);
    let dialog = dialog(&app, cx);
    let chosen = |cx: &mut TestAppContext| {
        dialog.read_with(cx, |dialog, _| {
            let offers = dialog.offers.iter().map(|offer| offer.is_chosen);
            offers.collect::<Vec<_>>()
        })
    };
    assert_eq!(chosen(cx), [true, false, false, false]);
    dialog.update(cx, |dialog, cx| dialog.choose_all(true, cx));
    assert_eq!(chosen(cx), [true, false, false, true]);
    dialog.update(cx, |dialog, cx| dialog.import(cx));
    let mut names = app.state.profiles.read_with(cx, |profiles, _| {
        let titles = profiles.all().iter().map(|profile| profile.title().to_owned());
        titles.collect::<Vec<_>>()
    });
    names.sort();
    assert_eq!(names, ["KNOWN", "github.com", "web"]);
}

#[gpui_kit::test]
fn a_missing_file_leads_to_choosing_one(cx: &mut TestAppContext) {
    let app = TestApp::start(cx);
    std::fs::write(app.path("chosen"), CONFIG).unwrap();
    app.picker.answer.borrow_mut().push(app.path("chosen"));
    let state = app.state.clone();
    let reader = Reader {
        home: app.path("home"),
        user: String::new(),
    };
    let window = cx.add_window(|_, _| Empty);
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.update(|window, cx| import_from(state.clone(), app.path("missing"), reader.clone(), window, cx));
    wait_until(&mut cx, |cx| cx.update(|cx| overlay::is_open(cx)));
    cx.update(|window, cx| {
        overlay::close_all(cx);
        choose_file(state, reader, window, cx);
    });
    wait_until(&mut cx, |cx| cx.update(|cx| overlay::is_open(cx)));
}
