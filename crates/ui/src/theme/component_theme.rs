use std::sync::Arc;

use gpui_kit::{
    App, Hsla,
    component::{Theme as ComponentTheme, ThemeColor, ThemeMode, highlighter::HighlightTheme},
    px,
};
use serde_json::json;

use super::{Colors, Theme, ThemeContext};
use crate::fonts;

/// Gives the controls that come from `gpui-kit` the same colors as our own.
pub(super) fn apply(theme: &Theme, cx: &mut App) {
    let colors = cx.colors();
    ComponentTheme::change(ThemeMode::Dark, None, cx);
    ComponentTheme::update(cx, |component| {
        apply_colors(&mut component.colors, colors);
        component.highlight_theme = Arc::new(highlight_theme(colors));
        component.font_family = fonts::INTERFACE.into();
        component.mono_font_family = fonts::CODE.into();
        component.mono_font_size = px(theme.code_size);
        component.radius = px(6.);
        component.radius_lg = px(10.);
        component.shadow = false;
        component.focus_ring = false;
    });
}

fn apply_colors(target: &mut ThemeColor, colors: &Colors) {
    target.background = colors.background;
    target.foreground = colors.text_1;
    target.muted = colors.surface_2;
    target.muted_foreground = colors.text_3;
    target.border = colors.line;
    target.window_border = colors.line_strong;
    target.input = colors.line_strong;
    target.ring = colors.accent;
    target.caret = colors.accent;
    target.selection = colors.accent.opacity(0.3);
    target.popover = colors.surface_1;
    target.popover_foreground = colors.text_1;
    target.overlay = colors.background.opacity(0.6);
    target.scrollbar = colors.background.opacity(0.);
    target.scrollbar_thumb = colors.line_strong;
    target.scrollbar_thumb_hover = colors.text_4;
    target.link = colors.accent;
    target.link_hover = colors.accent;
    target.link_active = colors.accent;
    target.drag_border = colors.accent;
    target.drop_target = colors.accent_soft;
    target.primary = colors.accent;
    target.primary_hover = colors.accent;
    target.primary_active = colors.accent;
    target.primary_foreground = colors.accent_ink;
    target.secondary = colors.surface_2;
    target.secondary_hover = colors.surface_3;
    target.secondary_active = colors.surface_3;
    target.secondary_foreground = colors.text_1;
    target.accent = colors.surface_3;
    target.accent_foreground = colors.text_1;
    target.list = colors.background;
    target.list_hover = colors.surface_2;
    target.list_active = colors.accent_soft;
    target.list_active_border = colors.accent;
    target.danger = colors.danger;
    target.warning = colors.warn;
    target.success = colors.ok;
    target.info = colors.accent;
}

fn highlight_theme(colors: &Colors) -> HighlightTheme {
    let ink = |color: Hsla| json!({ "color": color });
    let quiet = json!({ "color": colors.text_3, "font_style": "italic" });
    let definition = json!({
        "name": "Quay",
        "appearance": "dark",
        "style": {
            "editor.background": colors.surface_0,
            "editor.foreground": colors.text_1,
            "editor.active_line.background": colors.accent.opacity(0.07),
            "editor.line_number": colors.text_4,
            "editor.active_line_number": colors.accent,
            "editor.gutter.background": colors.surface_0,
            "editor.invisible": colors.text_4,
            "error": colors.danger,
            "warning": colors.warn,
            "info": colors.accent,
            "success": colors.ok,
            "hint": colors.text_3,
            "syntax": {
                "attribute": ink(colors.ok),
                "boolean": ink(colors.violet),
                "comment": quiet.clone(),
                "comment.doc": quiet,
                "constant": ink(colors.danger),
                "constructor": ink(colors.accent),
                "function": ink(colors.accent),
                "keyword": ink(colors.violet),
                "label": ink(colors.accent),
                "number": ink(colors.danger),
                "operator": ink(colors.text_2),
                "property": ink(colors.ok),
                "punctuation": ink(colors.text_2),
                "string": ink(colors.warn),
                "string.escape": ink(colors.danger),
                "tag": ink(colors.accent),
                "title": ink(colors.accent),
                "type": ink(colors.accent),
                "variable": ink(colors.text_1),
            }
        }
    });
    serde_json::from_value(definition).expect("the highlight theme matches the library's format")
}
