use std::sync::{Arc, LazyLock};

use image::{Frame, RgbaImage};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{ImageHrefResolver, Options, Tree, fontdb::Database};

use crate::picture::blue_first;
use crate::{Picture, PreviewError, Result};

/// Drawings are made larger than they are shown, so that they stay sharp when zoomed in.
const SHARPNESS: f32 = 2.;
const LONGEST_SIDE: std::ops::RangeInclusive<f32> = 1024.0..=4096.0;

static FONTS: LazyLock<Arc<Database>> = LazyLock::new(|| {
    let mut fonts = Database::new();
    fonts.load_system_fonts();
    Arc::new(fonts)
});

pub(crate) fn draw(svg: &str) -> Result<Picture> {
    let options = Options {
        fontdb: FONTS.clone(),
        // By default any file a drawing names is read, and on Windows that also reaches out to other computers.
        image_href_resolver: ImageHrefResolver {
            resolve_data: ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(|_, _| None),
        },
        ..Options::default()
    };
    let tree = Tree::from_str(svg, &options).map_err(|_| PreviewError::Damaged)?;
    let (width, height) = (tree.size().width(), tree.size().height());
    let longest = width.max(height);
    let scale = (longest * SHARPNESS).clamp(*LONGEST_SIDE.start(), *LONGEST_SIDE.end()) / longest;
    let side = |length: f32| (length * scale).round().max(1.) as u32;
    let mut pixels = Pixmap::new(side(width), side(height)).ok_or(PreviewError::TooLarge)?;
    resvg::render(&tree, Transform::from_scale(scale, scale), &mut pixels.as_mut());
    let (across, down) = (pixels.width(), pixels.height());
    let image = RgbaImage::from_raw(across, down, pixels.take_demultiplied()).ok_or(PreviewError::Damaged)?;
    Ok(Picture {
        frames: vec![blue_first(Frame::new(image))],
        width: width.round().max(1.) as u32,
        height: height.round().max(1.) as u32,
        format: "SVG",
        is_drawing: true,
    })
}
