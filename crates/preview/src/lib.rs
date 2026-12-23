//! Turns pictures and PDF pages into pixels. The files come from servers, so nothing in them is trusted: sizes are
//! limited, links to other files are not followed, and a decoder that panics only loses its own file.

mod drawing;
mod error;
mod kind;
mod pdf;
mod picture;

pub use error::PreviewError;
pub use image::Frame;
pub use kind::Kind;
pub use pdf::{Pdf, is_pdf};
pub use picture::{Picture, reduced};

type Result<T, E = PreviewError> = std::result::Result<T, E>;

/// Runs a decoder that must not take the app down with it.
fn guarded<T>(work: impl FnOnce() -> Result<T>) -> Result<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or(Err(PreviewError::Damaged))
}
