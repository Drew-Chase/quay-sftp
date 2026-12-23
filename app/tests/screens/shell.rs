use gpui_kit::TestAppContext;

use super::*;
use crate::support::TestApp;

#[gpui_kit::test]
fn commands_open_and_close_dialogs(cx: &mut TestAppContext) {
    let app = TestApp::start(cx);
    let state = app.state.clone();
    let (_shell, cx) = cx.add_window_view(|window, cx| Shell::new(state, window, cx));
    cx.run_until_parked();
    cx.dispatch_action(OpenSettings);
    cx.run_until_parked();
    assert!(cx.update(|_, cx| overlay::is_open(cx)));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!cx.update(|_, cx| overlay::is_open(cx)));
}
