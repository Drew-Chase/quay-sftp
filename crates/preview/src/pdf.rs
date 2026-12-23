use std::sync::mpsc;
use std::thread;

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::{DecryptionError, LoadPdfError, Pdf as Document};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::peniko::ImageAlphaType;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};
use image::{Frame, RgbaImage};
use tokio::sync::oneshot;

use crate::picture::blue_first;
use crate::{PreviewError, Result, guarded};

const LONGEST_SIDE: f32 = 4096.;
/// Files can nest their content deeply.
const STACK: usize = 16 * 1024 * 1024;

pub fn is_pdf(bytes: &[u8]) -> bool {
    bytes.starts_with(b"%PDF-")
}

struct Request {
    page: usize,
    scale: f32,
    answer: oneshot::Sender<Frame>,
}

/// An open PDF. It lives on a thread of its own, which ends when this is dropped.
#[derive(Debug)]
pub struct Pdf {
    /// Widths and heights in points, 72 to the inch.
    pub pages: Vec<(f32, f32)>,
    requests: mpsc::Sender<Request>,
}

impl Pdf {
    /// Reads the file and waits for its pages, so call it in the background.
    pub fn open(bytes: Vec<u8>) -> Result<Self> {
        let (requests, asked) = mpsc::channel();
        let (opened, opening) = mpsc::channel();
        let work = move || {
            let document = match guarded(|| Document::new(bytes).map_err(failed)) {
                Ok(document) => document,
                Err(error) => {
                    let _ = opened.send(Err(error));
                    return;
                }
            };
            let sizes = guarded(|| Ok(document.pages().iter().map(|page| page.render_dimensions()).collect()));
            if opened.send(sizes).is_ok() {
                draw_pages(&document, &asked);
            }
        };
        let thread = thread::Builder::new().name("pdf".to_owned()).stack_size(STACK);
        thread.spawn(work).map_err(|_| PreviewError::Unsupported)?;
        let pages: Vec<(f32, f32)> = opening.recv().unwrap_or(Err(PreviewError::Damaged))?;
        if pages.is_empty() {
            return Err(PreviewError::Empty);
        }
        Ok(Self { pages, requests })
    }

    /// Draws a page with `scale` pixels to the point. Pages nobody waits for any more are skipped. There is no answer
    /// for a page that can't be drawn.
    pub fn draw(&self, page: usize, scale: f32) -> impl Future<Output = Option<Frame>> + Send + use<> {
        let (answer, drawn) = oneshot::channel();
        let _ = self.requests.send(Request { page, scale, answer });
        async move { drawn.await.ok() }
    }
}

fn failed(error: LoadPdfError) -> PreviewError {
    match error {
        LoadPdfError::Decryption(DecryptionError::PasswordProtected) => PreviewError::Locked,
        LoadPdfError::Decryption(_) => PreviewError::Unsupported,
        LoadPdfError::Invalid => PreviewError::Damaged,
    }
}

fn draw_pages(document: &Document, asked: &mpsc::Receiver<Request>) {
    let mut cache = RenderCache::new();
    let settings = InterpreterSettings::default();
    for Request { page, scale, answer } in asked {
        if answer.is_closed() {
            continue;
        }
        let drawn = guarded(|| draw(document, page, scale, &cache, &settings));
        match drawn {
            Ok(frame) => drop(answer.send(frame)),
            // What a failed page left behind can't be relied on.
            Err(_) => cache = RenderCache::new(),
        }
    }
}

fn draw<'a>(
    document: &'a Document,
    page: usize,
    scale: f32,
    cache: &RenderCache<'a>,
    settings: &InterpreterSettings,
) -> Result<Frame> {
    let page = document.pages().get(page).ok_or(PreviewError::Damaged)?;
    let (width, height) = page.render_dimensions();
    if !(width >= 1. && height >= 1.) {
        return Err(PreviewError::Damaged);
    }
    let least = 1. / width.min(height);
    let scale = scale.min(LONGEST_SIDE / width.max(height)).max(least);
    let size = PixmapSettings {
        x_scale: scale,
        y_scale: scale,
        bg_color: WHITE,
    };
    let pixels = render(page, cache, settings, &RenderSettings::default(), &size);
    let (width, height) = (u32::from(pixels.width()), u32::from(pixels.height()));
    let bytes = pixels.take_rgba8(ImageAlphaType::Alpha);
    let image = RgbaImage::from_raw(width, height, bytes).ok_or(PreviewError::Damaged)?;
    Ok(blue_first(Frame::new(image)))
}
