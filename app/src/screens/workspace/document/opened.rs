use quay_preview::{Kind, Pdf, Picture, PreviewError, is_pdf};

use crate::session::text_file::{Encoding, LARGEST, decode};

const LARGEST_PREVIEW: u64 = 64 * 1024 * 1024;

/// A file that was read and is ready to be shown.
pub enum Opened {
    Text { text: String, encoding: Encoding },
    Picture(Picture),
    Pdf(Pdf),
}

/// How large a file may be. The editor is slower with large files than the previews are.
pub fn largest(name: &str) -> u64 {
    match Kind::of(name) {
        Some(Kind::Picture | Kind::Pdf) => LARGEST_PREVIEW,
        _ => LARGEST,
    }
}

/// Finds out what a file is. This takes a while for pictures and PDFs, so it belongs in the background.
pub fn open(name: &str, bytes: Vec<u8>) -> Result<Opened, String> {
    let kind = Kind::of(name);
    if is_pdf(&bytes) {
        return Pdf::open(bytes).map(Opened::Pdf).map_err(|error| error.to_string());
    }
    if kind == Some(Kind::Picture) {
        return match Picture::decode(name, &bytes) {
            Ok(picture) => Ok(Opened::Picture(picture)),
            // Endings such as .hdr are also used for text.
            Err(error) => open_text(bytes).map_err(|_| error.to_string()),
        };
    }
    if kind == Some(Kind::Pdf) {
        return open_text(bytes).map_err(|_| PreviewError::Damaged.to_string());
    }
    match decode(bytes.clone()) {
        Ok((text, encoding)) => Ok(Opened::Text { text, encoding }),
        // Pictures are often stored without an ending.
        Err(reason) => Picture::decode(name, &bytes)
            .map(Opened::Picture)
            .map_err(|_| reason.to_owned()),
    }
}

fn open_text(bytes: Vec<u8>) -> Result<Opened, &'static str> {
    decode(bytes).map(|(text, encoding)| Opened::Text { text, encoding })
}
