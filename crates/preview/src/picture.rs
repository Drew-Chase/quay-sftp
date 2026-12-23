use std::io::Cursor;

use image::codecs::{gif::GifDecoder, webp::WebPDecoder};
use image::imageops::{FilterType, thumbnail};
use image::{
    AnimationDecoder, DynamicImage, Frame, ImageBuffer, ImageDecoder, ImageError, ImageFormat, ImageReader, Limits,
    Rgba,
};

use crate::{PreviewError, Result, drawing, guarded};

/// Graphics cards can't hold wider pictures reliably.
const LONGEST_SIDE: u32 = 8192;
const MOST_MEMORY: u64 = 512 * 1024 * 1024;
/// Longer animations show their first picture only.
const MOST_ANIMATION: u64 = 256 * 1024 * 1024;

/// A decoded picture. Its pixels are blue first, as graphics cards like them.
#[derive(Clone)]
pub struct Picture {
    /// More than one for animations.
    pub frames: Vec<Frame>,
    pub width: u32,
    pub height: u32,
    pub format: &'static str,
    /// Drawings have a size but no pixels of their own.
    pub is_drawing: bool,
}

impl Picture {
    /// Trusts the content more than the name, because names are often wrong.
    pub fn decode(name: &str, bytes: &[u8]) -> Result<Self> {
        let format = match image::guess_format(bytes) {
            Ok(format) => format,
            Err(_) => ImageFormat::from_path(name).map_err(|_| PreviewError::Unsupported)?,
        };
        guarded(|| decode(bytes, format))
    }

    pub fn draw(svg: &str) -> Result<Self> {
        guarded(|| drawing::draw(svg))
    }

    /// Drawings have more pixels than their size asks for, which matters where pixels decide the size.
    pub fn at_natural_size(mut self) -> Self {
        for frame in &mut self.frames {
            let (across, down) = frame.buffer().dimensions();
            let scale = self.width as f32 / across as f32;
            if let Some(smaller) = reduced(frame.buffer(), (across, down), scale) {
                *frame = smaller;
            }
        }
        self
    }

    pub fn has_transparency(&self) -> bool {
        let mut frames = self.frames.iter();
        frames.any(|frame| frame.buffer().pixels().any(|pixel| pixel.0[3] != u8::MAX))
    }
}

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_alloc = Some(MOST_MEMORY);
    limits
}

fn failed(error: ImageError) -> PreviewError {
    match error {
        ImageError::Limits(_) => PreviewError::TooLarge,
        ImageError::Unsupported(_) => PreviewError::Unsupported,
        _ => PreviewError::Damaged,
    }
}

fn decode(bytes: &[u8], format: ImageFormat) -> Result<Picture> {
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits());
    let mut decoder = reader.into_decoder().map_err(failed)?;
    let (width, height) = decoder.dimensions();
    let pixels = u64::from(width) * u64::from(height);
    if decoder.total_bytes() > MOST_MEMORY || pixels * 4 > MOST_MEMORY {
        return Err(PreviewError::TooLarge);
    }
    if pixels == 0 {
        return Err(PreviewError::Damaged);
    }
    let picture = |frames: Vec<Frame>, width, height| Picture {
        frames: frames.into_iter().map(blue_first).collect(),
        width,
        height,
        format: name_of(format),
        is_drawing: false,
    };
    if width.max(height) <= LONGEST_SIDE
        && let Some(frames) = animation(bytes, format)
    {
        return Ok(picture(frames, width, height));
    }
    // Photos often store how the camera was held.
    let orientation = decoder.orientation().map_err(failed)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(failed)?;
    image.apply_orientation(orientation);
    let (width, height) = (image.width(), image.height());
    if width.max(height) > LONGEST_SIDE {
        image = image.resize(LONGEST_SIDE, LONGEST_SIDE, FilterType::Triangle);
    }
    Ok(picture(vec![Frame::new(image.into_rgba8())], width, height))
}

/// All pictures of an animation, or nothing when the file doesn't move or is too long.
fn animation(bytes: &[u8], format: ImageFormat) -> Option<Vec<Frame>> {
    let bytes = Cursor::new(bytes);
    let frames = match format {
        ImageFormat::Gif => {
            let mut decoder = GifDecoder::new(bytes).ok()?;
            decoder.set_limits(limits()).ok()?;
            decoder.into_frames()
        }
        ImageFormat::WebP => {
            let mut decoder = WebPDecoder::new(bytes).ok()?;
            if !decoder.has_animation() {
                return None;
            }
            decoder.set_limits(limits()).ok()?;
            decoder.into_frames()
        }
        _ => return None,
    };
    let mut kept = Vec::new();
    let mut memory = 0;
    for frame in frames {
        // A file that breaks off still shows what came before.
        let Ok(frame) = frame else { break };
        memory += frame.buffer().as_raw().len() as u64;
        if memory > MOST_ANIMATION {
            return None;
        }
        kept.push(frame);
    }
    (kept.len() > 1).then_some(kept)
}

pub(crate) fn blue_first(mut frame: Frame) -> Frame {
    for pixel in frame.buffer_mut().as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    frame
}

fn name_of(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Png => "PNG",
        ImageFormat::Jpeg => "JPEG",
        ImageFormat::Gif => "GIF",
        ImageFormat::WebP => "WebP",
        ImageFormat::Pnm => "PNM",
        ImageFormat::Tiff => "TIFF",
        ImageFormat::Tga => "TGA",
        ImageFormat::Dds => "DDS",
        ImageFormat::Bmp => "BMP",
        ImageFormat::Ico => "Icon",
        ImageFormat::Hdr => "HDR",
        ImageFormat::OpenExr => "OpenEXR",
        ImageFormat::Farbfeld => "farbfeld",
        ImageFormat::Qoi => "QOI",
        _ => "Picture",
    }
}

/// A smaller copy of a frame. Graphics cards leave out pixels when they shrink a picture a lot, this doesn't.
pub fn reduced(pixels: &[u8], (width, height): (u32, u32), scale: f32) -> Option<Frame> {
    let source = ImageBuffer::<Rgba<u8>, _>::from_raw(width, height, pixels)?;
    let side = |length: u32| ((length as f32 * scale).round() as u32).clamp(1, length.max(1));
    Some(Frame::new(thumbnail(&source, side(width), side(height))))
}
