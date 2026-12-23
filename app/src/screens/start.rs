mod connections;
mod form;

use gpui_kit::{
    AnyElement, App, AppContext, Bounds, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Pixels, Render, Styled, Subscription, Window, canvas, div, fill,
    linear_color_stop, linear_gradient, point, prelude::FluentBuilder, px, size,
};
use quay_core::{Profile, Secret};
use quay_ui::{prelude::*, scroll};

use crate::state::AppState;
use connections::Connections;
use form::ConnectionForm;

const GRID: f32 = 56.;
const TWO_COLUMNS: f32 = 900.;

pub enum StartEvent {
    Connect {
        profile: Box<Profile>,
        secret: Option<Secret>,
        remember: bool,
    },
}

/// The first screen: a form for a new connection and the list of saved ones.
pub struct StartScreen {
    form: Entity<ConnectionForm>,
    connections: Entity<Connections>,
    focus: FocusHandle,
    _events: [Subscription; 2],
}

impl EventEmitter<StartEvent> for StartScreen {}

impl StartScreen {
    pub fn new(state: AppState, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let form = cx.new(|cx| ConnectionForm::new(state.clone(), window, cx));
        let connections = cx.new(|cx| Connections::new(state, window, cx));
        let events = [
            cx.subscribe(&form, |_, _, event: &StartEvent, cx| cx.emit(event.copy())),
            cx.subscribe_in(&connections, window, |start, _, event, window, cx| match event {
                connections::Chosen::Connect(profile) => cx.emit(StartEvent::Connect {
                    profile: profile.clone(),
                    secret: None,
                    remember: true,
                }),
                connections::Chosen::Edit(profile) => start.edit(profile, window, cx),
                connections::Chosen::New => start.form.update(cx, |form, cx| form.clear(window, cx)),
            }),
        ];
        Self {
            form,
            connections,
            focus: cx.focus_handle(),
            _events: events,
        }
    }

    pub fn edit(&mut self, profile: &Profile, window: &mut Window, cx: &mut Context<Self>) {
        self.form.update(cx, |form, cx| form.edit(profile, window, cx));
    }
}

impl StartEvent {
    fn copy(&self) -> Self {
        let Self::Connect {
            profile,
            secret,
            remember,
        } = self;
        Self::Connect {
            profile: profile.clone(),
            secret: secret.clone(),
            remember: *remember,
        }
    }
}

impl Focusable for StartScreen {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for StartScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_wide = window.viewport_size().width >= px(TWO_COLUMNS);
        let left = column()
            .gap(px(28.))
            .px(px(if is_wide { 48. } else { 20. }))
            .py(px(40.))
            .min_h_full()
            .when(is_wide, |left| left.child(brand(cx)).child(div().flex_1()))
            .child(self.form.clone());
        let left = scroll::vertical("start-left").size_full().child(left);
        let right = div()
            .flex()
            .flex_col()
            .size_full()
            .px(px(if is_wide { 40. } else { 20. }))
            .pt(px(40.))
            .pb(px(20.))
            .child(self.connections.clone());
        let half = |content: AnyElement| div().flex_1().min_w_0().h_full().child(content);
        div()
            .relative()
            .size_full()
            .track_focus(&self.focus)
            .child(backdrop(cx))
            .child(
                div()
                    .flex()
                    .size_full()
                    .child(half(left.into_any_element()))
                    .child(half(right.into_any_element())),
            )
    }
}

fn brand(cx: &App) -> Div {
    let colors = cx.colors();
    let name = line()
        .items_end()
        .gap(px(0.))
        .child(title("Quay").size(56.).bold())
        .child(title(".").size(56.).bold().color(colors.accent));
    column()
        .gap(px(10.))
        .max_w(px(460.))
        .child(name)
        .child(
            body("Browse, edit and move files on your servers over SFTP, FTP and FTPS, with a shell and a code editor beside them.")
                .wrap()
                .size(13.5)
                .color(colors.text_2),
        )
        .child(code_small(format!("version {}", env!("CARGO_PKG_VERSION"))).color(colors.text_3))
}

/// The faint grid and the glow in the corner.
fn backdrop(cx: &App) -> impl IntoElement + use<> {
    let (grid, accent) = (cx.colors().text_1.opacity(0.025), cx.colors().accent);
    let glow = div()
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .h(px(320.))
        .bg(linear_gradient(
            0.,
            linear_color_stop(accent.opacity(0.07), 0.),
            linear_color_stop(accent.opacity(0.), 1.),
        ));
    let lines = canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window, _| {
            let step = px(GRID);
            let mut offset = step;
            while offset < bounds.size.width.max(bounds.size.height) {
                let across = Bounds::new(
                    point(bounds.left(), bounds.top() + offset),
                    size(bounds.size.width, px(1.)),
                );
                let down = Bounds::new(
                    point(bounds.left() + offset, bounds.top()),
                    size(px(1.), bounds.size.height),
                );
                window.paint_quad(fill(across.intersect(&bounds), grid));
                window.paint_quad(fill(down.intersect(&bounds), grid));
                offset += step;
            }
        },
    );
    div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .child(lines.absolute().size_full())
        .child(glow)
}
