use std::time::Duration;

use super::*;

#[test]
fn the_icon_rises_and_returns_within_a_round() {
    assert_eq!(height(Duration::ZERO), 0.);
    assert!((height(ROUND / 2) - 1.).abs() < 0.001);
    assert_eq!(height(ROUND), 0.);
}

#[gpui_kit::test]
fn it_floats_only_in_the_active_window(cx: &mut gpui_kit::TestAppContext) {
    let _app = crate::support::TestApp::start(cx);
    let (logo, cx) = cx.add_window_view(|_, _| Logo::new());
    let wait = |cx: &mut gpui_kit::VisualTestContext| {
        for _ in 0..30 {
            cx.executor().advance_clock(FRAME);
            cx.run_until_parked();
        }
    };
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    wait(cx);
    let floated = logo.read_with(cx, |logo, _| logo.floated);
    assert!(floated >= FRAME * 25, "it stopped after {floated:?}");
    cx.deactivate_window();
    cx.run_until_parked();
    let rested = logo.read_with(cx, |logo, _| logo.floated);
    wait(cx);
    assert_eq!(logo.read_with(cx, |logo, _| logo.floated), rested);
}
