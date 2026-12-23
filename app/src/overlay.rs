use gpui_kit::{
    AnyView, App, AppContext, Context, DismissEvent, Entity, EntityId, EventEmitter, Global, IntoElement,
    ParentElement, Render, Styled, Subscription, Window, div,
};

/// The dialogs that are open, the newest on top. The dialogs return the focus themselves.
#[derive(Default)]
struct Overlays(Vec<Overlay>);

struct Overlay {
    view: AnyView,
    _closed: Subscription,
}

struct GlobalOverlays(Entity<Overlays>);

impl Global for GlobalOverlays {}

pub fn init(cx: &mut App) {
    let overlays = cx.new(|_| Overlays::default());
    cx.set_global(GlobalOverlays(overlays));
}

/// Shows a dialog above everything until it emits [`DismissEvent`].
pub fn show<D: Render + EventEmitter<DismissEvent>>(dialog: Entity<D>, cx: &mut App) {
    let overlays = cx.global::<GlobalOverlays>().0.clone();
    overlays.update(cx, |overlays, cx| {
        let id = dialog.entity_id();
        overlays.0.push(Overlay {
            _closed: cx.subscribe(&dialog, move |overlays, _, _: &DismissEvent, cx| overlays.close(id, cx)),
            view: dialog.into(),
        });
        cx.notify();
    });
}

pub fn is_open(cx: &App) -> bool {
    !cx.global::<GlobalOverlays>().0.read(cx).0.is_empty()
}

/// Closes every dialog, because what they are about is gone.
pub fn close_all(cx: &mut App) {
    let overlays = cx.global::<GlobalOverlays>().0.clone();
    overlays.update(cx, |overlays, cx| {
        overlays.0.clear();
        cx.notify();
    });
}

pub fn layer(cx: &App) -> impl IntoElement + use<> {
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_0()
        .child(cx.global::<GlobalOverlays>().0.clone())
}

impl Overlays {
    fn close(&mut self, id: EntityId, cx: &mut Context<Self>) {
        self.0.retain(|overlay| overlay.view.entity_id() != id);
        cx.notify();
    }
}

impl Render for Overlays {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_0()
            .children(self.0.iter().map(|overlay| overlay.view.clone()))
    }
}
