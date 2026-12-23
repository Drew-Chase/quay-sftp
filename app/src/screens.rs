pub mod attempt;
pub mod dialogs;
mod palette;
mod settings;
pub mod shell;
pub mod start;
pub mod workspace;

use gpui_kit::{App, Hsla};
use quay_core::Tag;
use quay_ui::theme::ThemeContext;

pub use attempt::sentence;

pub fn tag_color(tag: Tag, cx: &App) -> Hsla {
    let colors = cx.colors();
    match tag {
        Tag::Production => colors.danger,
        Tag::Staging => colors.warn,
        Tag::Development => colors.ok,
        Tag::Personal => colors.violet,
    }
}
