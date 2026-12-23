use std::borrow::Cow;

use gpui_kit::App;

pub const INTERFACE: &str = "Inter";
pub const CODE: &str = "JetBrains Mono";

/// GPUI draws variable fonts only at their default weight here.
pub(crate) const DRAWS_ONLY_DEFAULT_WEIGHT: bool = cfg!(any(target_os = "linux", target_os = "freebsd"));

const FILES: [&[u8]; 2] = [
    include_bytes!("../../../.design/assets/fonts/Inter.ttf"),
    include_bytes!("../../../.design/assets/fonts/JetBrainsMono.ttf"),
];

pub(crate) fn load(cx: &App) {
    cx.text_system()
        .add_fonts(FILES.map(Cow::Borrowed).to_vec())
        .expect("the embedded fonts are valid");
}
