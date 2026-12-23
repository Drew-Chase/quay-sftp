use std::io::Cursor;

use image::codecs::gif::GifEncoder;
use image::{Frame, ImageFormat, Rgba, RgbaImage};
use quay_preview::{Kind, Pdf, Picture, PreviewError};

const RED: Rgba<u8> = Rgba([250, 20, 10, 255]);

fn written(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    let image = image::DynamicImage::from(RgbaImage::from_pixel(width, height, RED));
    match format {
        ImageFormat::Jpeg => image.to_rgb8().write_to(&mut bytes, format).unwrap(),
        _ => image.write_to(&mut bytes, format).unwrap(),
    }
    bytes.into_inner()
}

fn pdf(pages: &str, count: usize) -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Kids [{pages}] /Count {count} >>"),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R >>".to_owned(),
        "<< /Length 28 >>\nstream\n1 0 0 rg 0 0 100 100 re f   \nendstream".to_owned(),
    ];
    let mut file = "%PDF-1.4\n".to_owned();
    let mut places = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        places.push(file.len());
        file.push_str(&format!("{} 0 obj\n{object}\nendobj\n", index + 1));
    }
    let table = file.len();
    file.push_str("xref\n0 5\n0000000000 65535 f \n");
    for place in places {
        file.push_str(&format!("{place:010} 00000 n \n"));
    }
    file.push_str(&format!(
        "trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n"
    ));
    file.into_bytes()
}

#[test]
fn names_tell_how_a_file_is_shown() {
    assert_eq!(Kind::of("Photo.JPG"), Some(Kind::Picture));
    assert_eq!(Kind::of("a.webp"), Some(Kind::Picture));
    assert_eq!(Kind::of("logo.svg"), Some(Kind::Drawing));
    assert_eq!(Kind::of("README.md"), Some(Kind::Markdown));
    assert_eq!(Kind::of("index.html"), Some(Kind::Html));
    assert_eq!(Kind::of("manual.pdf"), Some(Kind::Pdf));
    assert_eq!(Kind::of("server.js"), None);
    assert_eq!(Kind::of("png"), None);
}

#[test]
fn common_pictures_are_read() {
    use ImageFormat::{Bmp, Gif, Ico, Jpeg, Png, Qoi, Tga, Tiff, WebP};
    for format in [Bmp, Gif, Ico, Jpeg, Png, Qoi, Tga, Tiff, WebP] {
        let name = format!("picture.{}", format.extensions_str()[0]);
        let picture =
            Picture::decode(&name, &written(40, 30, format)).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!((picture.width, picture.height), (40, 30), "{name}");
        let [blue, _, red, alpha] = picture.frames[0].buffer().get_pixel(20, 15).0;
        assert!(
            red > 200 && blue < 60 && alpha == 255,
            "{name} has its colors in the wrong order"
        );
    }
}

#[test]
fn the_content_counts_more_than_the_name() {
    let picture = Picture::decode("really-a-png.jpg", &written(4, 4, ImageFormat::Png)).unwrap();
    assert_eq!(picture.format, "PNG");
}

#[test]
fn animations_keep_their_pictures() {
    let mut bytes = Vec::new();
    let frames = [RED, Rgba([0, 0, 255, 255])].map(|color| Frame::new(RgbaImage::from_pixel(8, 8, color)));
    GifEncoder::new(&mut bytes).encode_frames(frames).unwrap();
    assert_eq!(Picture::decode("a.gif", &bytes).unwrap().frames.len(), 2);
}

#[test]
fn broken_and_oversized_pictures_are_refused() {
    let mut png = written(40, 30, ImageFormat::Png);
    png.truncate(40);
    assert_eq!(Picture::decode("a.png", &png).err(), Some(PreviewError::Damaged));
    assert_eq!(
        Picture::decode("a.png", b"plain text").err(),
        Some(PreviewError::Damaged)
    );
    // A bitmap that claims 60000 pixels each way in a few bytes.
    let mut huge = written(1, 1, ImageFormat::Bmp);
    huge[18..22].copy_from_slice(&60_000_i32.to_le_bytes());
    huge[22..26].copy_from_slice(&60_000_i32.to_le_bytes());
    assert_eq!(Picture::decode("a.bmp", &huge).err(), Some(PreviewError::TooLarge));
}

#[test]
fn very_wide_pictures_are_made_smaller() {
    let picture = Picture::decode("a.png", &written(9000, 10, ImageFormat::Png)).unwrap();
    assert_eq!((picture.width, picture.height), (9000, 10));
    assert_eq!(picture.frames[0].buffer().width(), 8192);
}

#[test]
fn drawings_do_not_read_other_files() {
    let folder = tempfile::tempdir().unwrap();
    let secret = folder.path().join("secret.png");
    std::fs::write(&secret, written(50, 50, ImageFormat::Png)).unwrap();
    let drawing = |content: &str| {
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="50" height="50">{content}</svg>"#);
        Picture::draw(&svg).unwrap()
    };
    let has_ink = |picture: &Picture| picture.frames[0].buffer().pixels().any(|pixel| pixel.0[3] != 0);
    assert!(has_ink(&drawing(r#"<rect width="50" height="50" fill="red"/>"#)));
    let path = secret.display().to_string().replace('\\', "/");
    let linked = drawing(&format!(r#"<image href="{path}" width="50" height="50"/>"#));
    assert!(!has_ink(&linked));
}

#[tokio::test]
async fn pages_of_a_pdf_are_drawn() {
    let document = Pdf::open(pdf("3 0 R", 1)).unwrap();
    assert_eq!(document.pages, [(200., 100.)]);
    let page = document.draw(0, 2.).await.unwrap();
    let pixels = page.buffer();
    assert_eq!(pixels.dimensions(), (400, 200));
    assert_eq!(pixels.get_pixel(50, 100).0, [0, 0, 255, 255]);
    assert_eq!(pixels.get_pixel(350, 100).0, [255, 255, 255, 255]);
    assert!(document.draw(7, 1.).await.is_none());
    let large = document.draw(0, 1000.).await.unwrap();
    assert!(large.buffer().width() <= 4096);
}

#[test]
fn unusable_pdfs_are_refused() {
    assert_eq!(
        Pdf::open(b"%PDF-1.4 nothing".to_vec()).err(),
        Some(PreviewError::Damaged)
    );
    assert!(Pdf::open(pdf("", 0)).is_err());
}
