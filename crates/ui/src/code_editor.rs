use gpui_kit::{
    App, AppContext, Entity, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window,
    component::input::{Editor, EditorState, TabSize},
    div, px, relative,
};

use crate::{
    fonts,
    theme::{Theme, ThemeContext},
};

/// Picks the highlighter from a file name. The names are the ones `gpui-kit` uses.
pub fn language_of(file_name: &str) -> &'static str {
    let name = file_name.to_ascii_lowercase();
    match name.as_str() {
        "makefile" | "gnumakefile" => return "make",
        ".bashrc" | ".profile" | ".zshrc" | ".bash_profile" => return "bash",
        _ if name.starts_with(".env") => return "bash",
        _ => {}
    }
    let ending = name.rsplit_once('.').map_or("", |(_, ending)| ending);
    match ending {
        "js" | "mjs" | "cjs" | "jsx" => "javascript",
        "ts" | "mts" | "cts" => "typescript",
        "tsx" => "tsx",
        "json" | "jsonc" | "webmanifest" => "json",
        "yml" | "yaml" => "yaml",
        "toml" => "toml",
        "html" | "htm" | "xml" | "svg" | "vue" => "html",
        "css" | "scss" | "less" => "css",
        "md" | "markdown" => "markdown",
        "sh" | "bash" | "zsh" => "bash",
        "py" => "python",
        "rb" => "ruby",
        "rs" => "rust",
        "go" => "go",
        "php" => "php",
        "java" => "java",
        "c" | "h" => "c",
        "cpp" | "hpp" | "cc" | "cxx" => "cpp",
        "cs" => "csharp",
        "sql" => "sql",
        "lua" => "lua",
        "diff" | "patch" => "diff",
        _ => "text",
    }
}

pub fn editor_state(
    language: &'static str,
    text: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<EditorState> {
    let text: SharedString = text.into();
    let tab_size = TabSize {
        tab_size: if text.contains("\n    ") && !text.contains("\n  ") {
            4
        } else {
            2
        },
        hard_tabs: text.contains("\n\t"),
    };
    cx.new(|cx| {
        EditorState::new(window, cx)
            .language(language)
            .line_number(true)
            .folding(false)
            .indent_guides(false)
            .soft_wrap(false)
            .tab_size(tab_size)
            .default_value(text)
    })
}

#[derive(IntoElement)]
pub struct CodeEditor {
    state: Entity<EditorState>,
    label: SharedString,
}

impl CodeEditor {
    pub fn new(state: &Entity<EditorState>, label: impl Into<SharedString>) -> Self {
        Self {
            state: state.clone(),
            label: label.into(),
        }
    }
}

impl RenderOnce for CodeEditor {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let size = Theme::global(cx).code_size;
        div().size_full().min_h_0().bg(cx.colors().surface_0).child(
            Editor::new(&self.state)
                .appearance(false)
                .bordered(false)
                .aria_label(self.label)
                .h(relative(1.))
                .font_family(fonts::CODE)
                .text_size(px(size))
                .line_height(px((size * 1.45).round())),
        )
    }
}

#[cfg(test)]
#[path = "../tests/code_editor.rs"]
mod tests;
