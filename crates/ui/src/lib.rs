pub mod button;
pub mod chip;
pub mod code_editor;
mod control;
pub mod dialog;
pub mod dock;
pub mod empty_state;
pub mod file_badge;
pub mod fonts;
pub mod frame;
pub mod icon;
pub mod layout;
pub mod menu;
pub mod prelude;
pub mod progress;
pub mod scroll;
pub mod segmented;
pub mod select;
pub mod style;
pub mod text;
pub mod text_field;
pub mod theme;
pub mod toast;
pub mod toggle;
pub mod tooltip;

use gpui_kit::App;

/// Prepares the fonts, colors and controls. Call it once, right after `gpui_kit::init`.
pub fn init(cx: &mut App) {
    fonts::load(cx);
    theme::init(cx);
    toast::init(cx);
    dock::init(cx);
}
