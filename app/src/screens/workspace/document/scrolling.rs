use gpui_kit::{Keystroke, Pixels, px};

const LINE: Pixels = px(48.);

/// What a key does to something that scrolls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scroll {
    /// How far the content moves right and down.
    By(Pixels, Pixels),
    ToStart,
    ToEnd,
}

impl Scroll {
    pub fn of(key: &Keystroke, page: Pixels) -> Option<Self> {
        let modifiers = key.modifiers;
        if modifiers.alt || modifiers.platform || modifiers.control {
            return None;
        }
        let page = (page - LINE).max(LINE);
        match key.key.as_str() {
            "up" => Some(Self::By(px(0.), -LINE)),
            "down" => Some(Self::By(px(0.), LINE)),
            "left" => Some(Self::By(-LINE, px(0.))),
            "right" => Some(Self::By(LINE, px(0.))),
            "pageup" => Some(Self::By(px(0.), -page)),
            "space" if modifiers.shift => Some(Self::By(px(0.), -page)),
            "pagedown" | "space" => Some(Self::By(px(0.), page)),
            "home" => Some(Self::ToStart),
            "end" => Some(Self::ToEnd),
            _ => None,
        }
    }
}
