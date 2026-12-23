use std::f32::consts::TAU;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use gpui_kit::{
    Context, Image, ImageFormat, IntoElement, ParentElement, Render, Styled, Task, Window, div, img, px, relative,
};
use quay_ui::prelude::*;

use super::glow;

const SIZE: f32 = 64.;
/// How far the icon rises.
const RISE: f32 = 6.;
const ROUND: Duration = Duration::from_secs(6);
const FRAME: Duration = Duration::from_millis(33);

/// The app icon, floating slowly in its own light. It rests while the window is in the background.
pub(super) struct Logo {
    floated: Duration,
    next_frame: Option<Task<()>>,
}

impl Logo {
    pub fn new() -> Self {
        Self {
            floated: Duration::ZERO,
            next_frame: None,
        }
    }

    fn float_on(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !window.is_window_active() || cx.reduce_motion() {
            self.next_frame = None;
        } else if self.next_frame.is_none() {
            self.next_frame = Some(cx.spawn(async move |logo, cx| {
                cx.background_executor().timer(FRAME).await;
                let _ = logo.update(cx, |logo, cx| {
                    logo.floated += FRAME;
                    logo.next_frame = None;
                    cx.notify();
                });
            }));
        }
    }
}

/// From 0 to 1 and back, slow at both ends.
fn height(floated: Duration) -> f32 {
    let round = floated.as_millis() % ROUND.as_millis();
    let part = round as f32 / ROUND.as_millis() as f32;
    (1. - (part * TAU).cos()) / 2.
}

impl Render for Logo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        static DRAWING: LazyLock<Arc<Image>> = LazyLock::new(|| {
            let drawing = include_bytes!("../../../../.design/assets/logo/app-icon.svg");
            Arc::new(Image::from_bytes(ImageFormat::Svg, drawing.to_vec()))
        });
        self.float_on(window, cx);
        let height = height(self.floated);
        let light = glow(cx.colors().accent.opacity(0.45 + 0.25 * height), 34. + 10. * height);
        let icon = div()
            .absolute()
            .top(px(-RISE * height))
            .size(px(SIZE))
            .child(light.left(relative(0.22)).top(relative(0.28)).size(relative(0.56)))
            .child(img(DRAWING.clone()).absolute().size_full());
        div().relative().flex_none().size(px(SIZE)).child(icon)
    }
}

#[cfg(test)]
#[path = "../../../tests/screens/start/logo.rs"]
mod tests;
