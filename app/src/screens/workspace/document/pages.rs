use std::ops::Range;
use std::sync::Arc;

use gpui_kit::{
    App, Bounds, Context, ElementId, FocusHandle, Focusable, ImageSource, InteractiveElement, IntoElement, IsZero,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, ObjectFit, ParentElement, Pixels, Point, Render,
    RenderImage, ScrollEvent, ScrollHandle, Size, StatefulInteractiveElement, Styled, StyledImage, Subscription, Task,
    Window, canvas,
    component::scroll::{ScrollableElement, ScrollbarAxis},
    div, fill, img, point,
    prelude::FluentBuilder,
    px, size,
};
use quay_preview::{Frame, Pdf, Picture, reduced};
use quay_ui::{prelude::*, theme::oklch};

use super::scrolling::Scroll;

const MARGIN: f32 = 24.;
const GAP: f32 = 16.;
const ZOOM_STEP: f32 = 1.25;
const ZOOMS: std::ops::RangeInclusive<f32> = 0.05..=16.;
/// Small drawings such as icons are shown at least this large.
const SMALLEST_DRAWING: f32 = 480.;
const WIDEST_PDF: f32 = 1.6;
/// Pages this far outside the view are drawn ahead, and those further away are forgotten.
const AHEAD: usize = 1;
const KEPT: usize = 3;
const SQUARE: f32 = 10.;
/// Pictures shown smaller than this share of their size get a smaller copy.
const SHRINKS: f32 = 0.7;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Zoom {
    Fit,
    Exactly(f32),
}

enum Source {
    Picture {
        image: Arc<RenderImage>,
        format: &'static str,
        is_drawing: bool,
    },
    Pdf(Pdf),
}

struct Page {
    /// In pixels of a picture or points of a PDF.
    size: Size<f32>,
    drawn: Option<Arc<RenderImage>>,
    has_transparency: bool,
    /// The scale it was drawn with, or is being drawn with.
    scale: f32,
    drawing: Option<Task<()>>,
    has_failed: bool,
}

/// Where the pages are, from the top left of everything that scrolls.
#[derive(Clone, Debug, Default, PartialEq)]
struct Places {
    pages: Vec<Bounds<Pixels>>,
    size: Size<Pixels>,
}

impl Places {
    fn new(pages: impl Iterator<Item = Size<f32>> + Clone, zoom: f32, view: Size<Pixels>) -> Self {
        let widest = pages.clone().map(|page| page.width).fold(0., f32::max) * zoom;
        let width = (widest + MARGIN * 2.).max(view.width.as_f32());
        let mut top = MARGIN;
        let mut places = Vec::new();
        for page in pages {
            let size = size(px(page.width * zoom), px(page.height * zoom));
            places.push(Bounds::new(point((px(width) - size.width) / 2., px(top)), size));
            top += size.height.as_f32() + GAP;
        }
        let height = top - GAP + MARGIN;
        let spare = ((view.height.as_f32() - height) / 2.).max(0.);
        for place in &mut places {
            place.origin.y += px(spare);
        }
        Self {
            pages: places,
            size: size(px(width), px(height).max(view.height)),
        }
    }

    fn visible(&self, top: Pixels, height: Pixels) -> Range<usize> {
        let first = self.pages.partition_point(|page| page.bottom() < top);
        let last = self.pages.partition_point(|page| page.top() < top + height);
        first..last.max(first)
    }
}

/// Shows a picture or the pages of a PDF, with zooming.
pub struct PagesView {
    source: Source,
    pages: Vec<Page>,
    zoom: Zoom,
    /// The zoom of the last drawing. 1 is the natural size.
    factor: f32,
    places: Places,
    view: Size<Pixels>,
    scroll: ScrollHandle,
    /// Where the mouse took hold of the page, and how far it was scrolled then.
    grabbed: Option<(Point<Pixels>, Point<Pixels>)>,
    focus: FocusHandle,
    _release: Subscription,
}

impl PagesView {
    pub fn picture(picture: Picture, cx: &mut Context<Self>) -> Self {
        let page = Page {
            size: size(picture.width as f32, picture.height as f32),
            has_transparency: picture.has_transparency(),
            drawn: None,
            scale: 0.,
            drawing: None,
            has_failed: false,
        };
        let source = Source::Picture {
            image: Arc::new(RenderImage::new(picture.frames)),
            format: picture.format,
            is_drawing: picture.is_drawing,
        };
        Self::new(source, vec![page], cx)
    }

    pub fn pdf(pdf: Pdf, cx: &mut Context<Self>) -> Self {
        let pages = pdf.pages.iter().map(|(width, height)| Page {
            size: size(width.max(1.), height.max(1.)),
            has_transparency: false,
            drawn: None,
            scale: 0.,
            drawing: None,
            has_failed: false,
        });
        let pages = pages.collect();
        Self::new(Source::Pdf(pdf), pages, cx)
    }

    fn new(source: Source, pages: Vec<Page>, cx: &mut Context<Self>) -> Self {
        Self {
            source,
            pages,
            zoom: Zoom::Fit,
            factor: 1.,
            places: Places::default(),
            view: Size::default(),
            scroll: ScrollHandle::new(),
            grabbed: None,
            focus: cx.focus_handle(),
            _release: cx.on_release(|view, cx| {
                // Graphics memory isn't freed on its own.
                for image in view.pages.iter_mut().filter_map(|page| page.drawn.take()) {
                    cx.drop_image(image, None);
                }
                if let Source::Picture { image, .. } = &view.source {
                    cx.drop_image(image.clone(), None);
                }
            }),
        }
    }

    /// What the file is, such as its size or how many pages it has.
    pub fn description(&self) -> String {
        match &self.source {
            Source::Picture { format, .. } => {
                let size = self.pages[0].size;
                format!("{format} · {} × {}", size.width, size.height)
            }
            Source::Pdf(_) => format!("PDF · page {} of {}", self.current_page() + 1, self.pages.len()),
        }
    }

    pub fn mark(&self) -> Icon {
        match self.source {
            Source::Picture { .. } => Icon::Image,
            Source::Pdf(_) => Icon::File,
        }
    }

    pub fn percent(&self) -> u32 {
        (self.factor * 100.).round() as u32
    }

    pub fn fits(&self) -> bool {
        self.zoom == Zoom::Fit
    }

    pub fn zoom_in(&mut self, cx: &mut Context<Self>) {
        self.set_zoom(Zoom::Exactly(self.factor * ZOOM_STEP), cx);
    }

    pub fn zoom_out(&mut self, cx: &mut Context<Self>) {
        self.set_zoom(Zoom::Exactly(self.factor / ZOOM_STEP), cx);
    }

    pub fn natural_size(&mut self, cx: &mut Context<Self>) {
        self.set_zoom(Zoom::Exactly(1.), cx);
    }

    pub fn fit(&mut self, cx: &mut Context<Self>) {
        self.set_zoom(Zoom::Fit, cx);
    }

    fn set_zoom(&mut self, zoom: Zoom, cx: &mut Context<Self>) {
        self.zoom = match zoom {
            Zoom::Exactly(factor) => Zoom::Exactly(factor.clamp(*ZOOMS.start(), *ZOOMS.end())),
            Zoom::Fit => Zoom::Fit,
        };
        cx.notify();
    }

    fn current_page(&self) -> usize {
        let middle = self.view.height / 2. - self.scroll.offset().y;
        let after = self.places.pages.partition_point(|page| page.top() <= middle);
        after.saturating_sub(1).min(self.pages.len() - 1)
    }

    /// How many points of the screen one unit of a page takes at its natural size.
    fn unit(&self, window: &Window) -> f32 {
        match &self.source {
            Source::Picture { is_drawing: true, .. } => 1.,
            Source::Picture { .. } => 1. / window.scale_factor(),
            Source::Pdf(_) => 96. / 72.,
        }
    }

    fn fitting(&self, unit: f32) -> f32 {
        let widest = self.pages.iter().map(|page| page.size.width).fold(1., f32::max) * unit;
        let tallest = self.pages.iter().map(|page| page.size.height).fold(1., f32::max) * unit;
        let across = (self.view.width.as_f32() - MARGIN * 2.).max(1.) / widest;
        let down = (self.view.height.as_f32() - MARGIN * 2.).max(1.) / tallest;
        let factor = match &self.source {
            Source::Picture { is_drawing: true, .. } => {
                let enlarged = (SMALLEST_DRAWING / widest.max(tallest)).max(1.);
                across.min(down).min(enlarged)
            }
            Source::Picture { .. } => across.min(down).min(1.),
            Source::Pdf(_) => across.min(WIDEST_PDF),
        };
        factor.clamp(0.001, *ZOOMS.end())
    }

    /// Works out where the pages are now, and keeps the middle of the view where it was.
    fn arrange(&mut self, window: &Window) {
        if self.view.is_zero() {
            return;
        }
        let unit = self.unit(window);
        self.factor = match self.zoom {
            Zoom::Fit => self.fitting(unit),
            Zoom::Exactly(factor) => factor,
        };
        let sizes = self.pages.iter().map(|page| page.size);
        let places = Places::new(sizes, self.factor * unit, self.view);
        if places == self.places {
            return;
        }
        let (before, offset) = (self.places.size, self.scroll.offset());
        if before.width > px(0.) && before.height > px(0.) {
            let kept = |offset: Pixels, view: Pixels, before: Pixels, now: Pixels| {
                let middle = view / 2. - offset;
                (view / 2. - middle * (now / before)).clamp((view - now).min(px(0.)), px(0.))
            };
            self.scroll.set_offset(point(
                kept(offset.x, self.view.width, before.width, places.size.width),
                kept(offset.y, self.view.height, before.height, places.size.height),
            ));
        }
        self.places = places;
    }

    /// Asks for the pages in view and lets go of those far away.
    fn draw_pages(&mut self, visible: &Range<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let scale = self.factor * self.unit(window) * window.scale_factor();
        if self.view.is_zero() {
            return;
        }
        let pdf = match &self.source {
            Source::Pdf(pdf) => pdf,
            Source::Picture { image, .. } => {
                let shrinking = shrink(image, &mut self.pages[0], scale);
                if let Some(shrinking) = shrinking {
                    let shrinking = cx.background_executor().spawn(shrinking);
                    self.pages[0].drawing = Some(cx.spawn_in(window, async move |view, cx| {
                        let frame = shrinking.await;
                        let _ = view.update_in(cx, |view, window, cx| view.show(0, frame, window, cx));
                    }));
                }
                return;
            }
        };
        for (index, page) in self.pages.iter_mut().enumerate() {
            let near = |distance: usize| index + distance >= visible.start && index < visible.end + distance;
            if !near(KEPT) {
                page.drawing = None;
                page.scale = 0.;
                if let Some(image) = page.drawn.take() {
                    cx.drop_image(image, Some(window));
                }
                continue;
            }
            if !near(AHEAD) || page.has_failed || (page.scale / scale - 1.).abs() < 0.01 {
                continue;
            }
            page.scale = scale;
            let drawing = pdf.draw(index, scale);
            page.drawing = Some(cx.spawn_in(window, async move |view, cx| {
                let frame = drawing.await;
                let _ = view.update_in(cx, |view, window, cx| view.show(index, frame, window, cx));
            }));
        }
    }

    fn show(&mut self, index: usize, frame: Option<Frame>, window: &mut Window, cx: &mut Context<Self>) {
        let page = &mut self.pages[index];
        page.has_failed = frame.is_none() && matches!(self.source, Source::Pdf(_));
        page.drawing = None;
        let image = frame.map(|frame| Arc::new(RenderImage::new(vec![frame])));
        if let Some(old) = std::mem::replace(&mut page.drawn, image) {
            cx.drop_image(old, Some(window));
        }
        cx.notify();
    }

    fn scroll(&mut self, scroll: Scroll, cx: &mut Context<Self>) {
        let lowest = point(
            (self.view.width - self.places.size.width).min(px(0.)),
            (self.view.height - self.places.size.height).min(px(0.)),
        );
        let now = self.scroll.offset();
        let wanted = match scroll {
            Scroll::By(right, down) => point(now.x - right, now.y - down),
            Scroll::ToStart => point(now.x, px(0.)),
            Scroll::ToEnd => point(now.x, lowest.y),
        };
        self.scroll.set_offset(point(
            wanted.x.clamp(lowest.x, px(0.)),
            wanted.y.clamp(lowest.y, px(0.)),
        ));
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let zooms = !key.modifiers.alt && (!key.modifiers.shift || key.key == "+" || key.key == "=");
        match key.key.as_str() {
            "=" | "+" if zooms => self.zoom_in(cx),
            "-" if zooms => self.zoom_out(cx),
            "0" if zooms => self.fit(cx),
            "1" if zooms => self.natural_size(cx),
            _ => match Scroll::of(key, self.view.height) {
                Some(scroll) => self.scroll(scroll, cx),
                None => return,
            },
        }
        cx.stop_propagation();
    }

    fn on_wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        // The scroll bars and the page number follow in any case.
        cx.notify();
        if !event.modifiers.secondary(cx) {
            return;
        }
        cx.stop_propagation();
        let distance = event.delta.pixel_delta(px(20.)).y.as_f32();
        self.set_zoom(Zoom::Exactly(self.factor * (distance / 200.).exp()), cx);
    }

    fn on_press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        self.grabbed = Some((event.position, self.scroll.offset()));
    }

    fn on_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.grabbed = None;
        }
        if let Some((start, offset)) = self.grabbed {
            let wanted = offset + (event.position - start);
            let now = self.scroll.offset();
            self.scroll(Scroll::By(now.x - wanted.x, now.y - wanted.y), cx);
        }
    }

    fn page(&self, index: usize, cx: &App) -> impl IntoElement + use<> {
        let (page, place) = (&self.pages[index], self.places.pages[index]);
        let is_pdf = matches!(self.source, Source::Pdf(_));
        let image = page.drawn.clone().or_else(|| match &self.source {
            Source::Picture { image, .. } => Some(image.clone()),
            Source::Pdf(_) => None,
        });
        div()
            .absolute()
            .left(place.origin.x)
            .top(place.origin.y)
            .w(place.size.width)
            .h(place.size.height)
            .when(is_pdf, |sheet| sheet.bg(gpui_kit::white()))
            .when(page.has_transparency, |sheet| sheet.child(checkered()))
            .when_some(image, |sheet, image| {
                sheet.child(
                    img(ImageSource::Render(image))
                        .id(ElementId::from(("page-image", index)))
                        .size_full()
                        .object_fit(ObjectFit::Fill),
                )
            })
            .when(page.has_failed, |sheet| {
                let text = note("This page can't be drawn.").color(cx.colors().surface_3);
                sheet.child(div().p(px(24.)).child(text))
            })
    }
}

/// Makes a copy for the size a picture is shown at, unless it is nearly as large as the picture itself.
fn shrink(
    image: &Arc<RenderImage>,
    page: &mut Page,
    scale: f32,
) -> Option<impl Future<Output = Option<Frame>> + Send + use<>> {
    let pixels = image.size(0);
    let share = scale * page.size.width / (pixels.width.0 as f32).max(1.);
    if page.scale == share || image.frame_count() > 1 {
        return None;
    }
    page.scale = share;
    page.drawing = None;
    if share >= SHRINKS {
        page.drawn = None;
        return None;
    }
    let image = image.clone();
    Some(async move {
        reduced(
            image.as_bytes(0)?,
            (pixels.width.0 as u32, pixels.height.0 as u32),
            share,
        )
    })
}

/// Shows where a picture is see-through, also when its ink is as dark as the app.
fn checkered() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |bounds, (), window, _| {
            window.paint_quad(fill(bounds, oklch(0.36, 0., 0.)));
            let seen = bounds.intersect(&window.content_mask().bounds);
            if seen.size.width <= px(0.) || seen.size.height <= px(0.) {
                return;
            }
            let index = |length: Pixels| (length.as_f32() / SQUARE).floor() as i32;
            let from = seen.origin - bounds.origin;
            let to = seen.bottom_right() - bounds.origin;
            let light = oklch(0.43, 0., 0.);
            for row in index(from.y)..=index(to.y) {
                for column in (index(from.x)..=index(to.x)).filter(|column| (column + row) % 2 == 0) {
                    let corner = point(px(column as f32 * SQUARE), px(row as f32 * SQUARE));
                    let square = Bounds::new(bounds.origin + corner, size(px(SQUARE), px(SQUARE)));
                    window.paint_quad(fill(square.intersect(&bounds), light));
                }
            }
        },
    )
    .absolute()
    .size_full()
}

impl Focusable for PagesView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for PagesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.arrange(window);
        let visible = self.places.visible(-self.scroll.offset().y, self.view.height);
        self.draw_pages(&visible, window, cx);
        let is_larger = self.places.size.width > self.view.width || self.places.size.height > self.view.height;
        let pages: Vec<_> = visible.map(|index| self.page(index, cx)).collect();
        let view = cx.entity();
        let measure = canvas(
            move |bounds, window, cx| {
                if view.read(cx).view != bounds.size {
                    // Views can't change while they are drawn.
                    window.defer(cx, move |_, cx| {
                        view.update(cx, |view, cx| {
                            view.view = bounds.size;
                            cx.notify();
                        });
                    });
                }
            },
            |_, (), _, _| {},
        );
        let sheet = div()
            .relative()
            .flex_none()
            .w(self.places.size.width)
            .h(self.places.size.height)
            .on_scroll(cx.listener(Self::on_wheel))
            .children(pages);
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_press))
            .on_mouse_move(cx.listener(Self::on_move))
            .when(is_larger, |view| view.cursor_grab())
            .child(measure.absolute().size_full())
            .child(
                div()
                    .id("pages")
                    .size_full()
                    .overflow_scroll()
                    .track_scroll(&self.scroll)
                    .child(sheet),
            )
            .scrollbar(&self.scroll, ScrollbarAxis::Both)
    }
}

#[cfg(test)]
#[path = "../../../../tests/screens/workspace/pages.rs"]
mod tests;
