use gpui_kit::{
    Context, Div, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, Styled, Window,
    WindowControlArea, div, prelude::FluentBuilder, px,
};
use quay_ui::frame::{self, WindowButtons};

use super::Shell;
use crate::commands::Quit;

const TRAFFIC_LIGHTS_WIDTH: f32 = 72.;

impl Shell {
    pub(super) fn title_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let supported = self.window_frame.supported(window);
        let buttons = self.window_frame.has_app_buttons(window).then(|| {
            WindowButtons::new(|_, window, cx| window.dispatch_action(Box::new(Quit), cx))
                .can_minimize(supported.minimize)
                .can_maximize(supported.maximize)
        });
        let content = self.workspace.as_ref().map(|workspace| {
            workspace.update(cx, |workspace, cx| {
                workspace.title_content(window, cx).into_any_element()
            })
        });
        let is_connected = content.is_some();
        // The controls fill the bar while connected, so handles at both ends move the window.
        let handle = |cx: &mut Context<Self>| moves_window(div().flex_none().w(px(14.)).h_full(), cx);
        let bar = match is_connected {
            true => frame::title_bar(cx),
            false => frame::floating_title_bar(concat!("QUAY · v", env!("CARGO_PKG_VERSION")), cx),
        };
        bar.gap(px(0.))
            .when(self.window_frame.has_traffic_lights(window), |bar| {
                bar.pl(px(TRAFFIC_LIGHTS_WIDTH))
            })
            .child(handle(cx))
            .when(!is_connected, |bar| {
                bar.child(moves_window(div().flex_1().h_full(), cx))
            })
            .children(content)
            .child(handle(cx).when(is_connected, |handle| handle.w(px(40.))))
            .children(buttons)
    }
}

/// Windows moves the window itself. The other systems have to be told.
fn moves_window(area: Div, cx: &mut Context<Shell>) -> Div {
    let area = area.window_control_area(WindowControlArea::Drag);
    if cfg!(windows) {
        return area;
    }
    let pressed = cx.listener(|shell, event: &MouseDownEvent, window, _| {
        shell.may_drag_window = event.click_count == 1;
        if event.click_count == 2 {
            double_click(shell.window_frame.supported(window).maximize, window);
        }
    });
    let moved = cx.listener(|shell, _, window, _| {
        if std::mem::take(&mut shell.may_drag_window) {
            window.start_window_move();
        }
    });
    area.on_mouse_down(MouseButton::Left, pressed)
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|shell, _, _, _| shell.may_drag_window = false),
        )
        .on_mouse_up_out(
            MouseButton::Left,
            cx.listener(|shell, _, _, _| shell.may_drag_window = false),
        )
        .on_mouse_move(moved)
        .when(cfg!(target_os = "linux"), |area| {
            area.on_mouse_down(MouseButton::Right, |event, window, _| {
                if window.window_controls().window_menu {
                    window.show_window_menu(event.position);
                }
            })
        })
}

fn double_click(can_maximize: bool, window: &Window) {
    if cfg!(target_os = "macos") {
        window.titlebar_double_click();
    } else if can_maximize {
        window.zoom_window();
    }
}
