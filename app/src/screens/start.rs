mod connections;
mod form;

use std::sync::{Arc, LazyLock};

use gpui_kit::{
    AnyElement, App, AppContext, Bounds, BoxShadow, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, Hsla,
    Image, ImageFormat, InteractiveElement, IntoElement, ParentElement, Pixels, Render, Styled, Subscription, Window,
    canvas, div, fill, img, linear_color_stop, linear_gradient, point, prelude::FluentBuilder, px, relative, size,
};
use quay_core::{Profile, Secret};
use quay_ui::{frame, prelude::*, scroll};

use crate::state::AppState;
use connections::Connections;
use form::ConnectionForm;

const GRID: f32 = 56.;
const TWO_COLUMNS: f32 = 900.;
const TALL_WINDOW: f32 = 800.;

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
        let is_tall = window.viewport_size().height >= px(TALL_WINDOW);
        let left = column()
            .gap(px(28.))
            .px(px(if is_wide { 48. } else { 20. }))
            .pt(px(20.))
            .pb(px(28.))
            .min_h_full()
            .when(is_wide, |left| left.child(brand(is_tall, cx)).child(div().flex_1()))
            .child(self.form.clone());
        let left = scroll::vertical("start-left").size_full().child(left);
        let right = div()
            .flex()
            .flex_col()
            .size_full()
            .px(px(if is_wide { 40. } else { 20. }))
            .pt(px(20.))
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
                    .pt(px(frame::TITLE_BAR_HEIGHT))
                    .child(half(left.into_any_element()))
                    .child(half(right.into_any_element())),
            )
    }
}

/// The app icon in its own light.
fn mark(cx: &App) -> Div {
    static DRAWING: LazyLock<Arc<Image>> = LazyLock::new(|| {
        let drawing = include_bytes!("../../../.design/assets/logo/app-icon.svg");
        Arc::new(Image::from_bytes(ImageFormat::Svg, drawing.to_vec()))
    });
    let light = glow(cx.colors().accent.opacity(0.5), 34.);
    div()
        .relative()
        .flex_none()
        .size(px(64.))
        .child(light.left(px(14.)).top(px(18.)).size(px(36.)))
        .child(img(DRAWING.clone()).absolute().size_full())
}

fn brand(is_tall: bool, cx: &App) -> Div {
    let colors = cx.colors();
    let name = line()
        .items_end()
        .gap(px(0.))
        .child(title("Quay").size(56.).bold())
        .child(title(".").size(56.).bold().color(colors.accent));
    column()
        .gap(px(10.))
        .max_w(px(460.))
        .child(match is_tall {
            true => column().gap(px(14.)).child(mark(cx)).child(name),
            false => line().gap(px(14.)).child(mark(cx)).child(name),
        })
        .child(
            body("Browse, edit and move files on your servers over SFTP, FTP and FTPS, with a shell and a code editor beside them.")
                .wrap()
                .size(13.5)
                .color(colors.text_2),
        )
}

/// A soft round light. It is a blurred shadow, because GPUI only draws straight gradients.
fn glow(color: Hsla, blur: f32) -> Div {
    let light = BoxShadow::new(px(0.), px(0.), color).blur_radius(px(blur));
    div().absolute().rounded_full().shadow(vec![light])
}

/// The grid and the lights behind it.
fn backdrop(cx: &App) -> impl IntoElement + use<> {
    let (accent, violet) = (cx.colors().accent, cx.colors().violet);
    let across_ink = linear_gradient(
        90.,
        linear_color_stop(accent.opacity(0.20), 0.),
        linear_color_stop(violet.opacity(0.10), 1.),
    );
    let down_ink = linear_gradient(
        180.,
        linear_color_stop(accent.opacity(0.07), 0.),
        linear_color_stop(accent.opacity(0.20), 1.),
    );
    let lines = canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window, _| {
            let mut top = bounds.top() + px(GRID);
            while top < bounds.bottom() {
                let across = Bounds::new(point(bounds.left(), top), size(bounds.size.width, px(1.)));
                window.paint_quad(fill(across, across_ink));
                top += px(GRID);
            }
            let mut left = bounds.left() + px(GRID);
            while left < bounds.right() {
                let down = Bounds::new(point(left, bounds.top()), size(px(1.), bounds.size.height));
                window.paint_quad(fill(down, down_ink));
                left += px(GRID);
            }
        },
    );
    div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .child(
            glow(accent.opacity(0.85), 220.)
                .left(relative(0.02))
                .bottom(px(-120.))
                .w(relative(0.42))
                .h(px(260.)),
        )
        .child(
            glow(accent.opacity(0.42), 200.)
                .left(relative(0.16))
                .top(relative(0.30))
                .w(relative(0.26))
                .h(relative(0.30)),
        )
        .child(
            glow(violet.opacity(0.75), 220.)
                .right(relative(-0.04))
                .top(px(-140.))
                .w(relative(0.30))
                .h(px(220.)),
        )
        .child(lines.absolute().size_full())
}
