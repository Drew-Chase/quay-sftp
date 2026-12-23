use gpui_kit::{App, FontWeight, IntoElement, ParentElement, RenderOnce, Styled, Window, div, px};

use crate::{
    fonts,
    icon::{Icon, icon},
    theme::{ThemeContext, oklch},
};

/// What a file looks like, judged by its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    Letters(&'static str),
    Icon(Icon),
}

/// Pairs a hue in degrees with a mark. The endings are lower case.
const KINDS: &[(&[&str], f32, Mark)] = &[
    (&["js", "mjs", "cjs", "jsx"], 90., Mark::Letters("JS")),
    (&["ts", "mts", "cts", "tsx"], 240., Mark::Letters("TS")),
    (&["py"], 155., Mark::Letters("PY")),
    (&["rb"], 25., Mark::Letters("RB")),
    (&["rs"], 40., Mark::Letters("RS")),
    (&["go"], 210., Mark::Letters("GO")),
    (&["php"], 285., Mark::Letters("PHP")),
    (&["java", "jar", "kt"], 30., Mark::Letters("JV")),
    (&["c", "h", "cpp", "hpp", "cc"], 250., Mark::Letters("C")),
    (&["cs"], 300., Mark::Letters("C#")),
    (&["html", "htm"], 35., Mark::Letters("H")),
    (&["css", "scss", "sass", "less"], 260., Mark::Letters("CSS")),
    (&["md", "markdown", "rst"], 220., Mark::Letters("MD")),
    (&["txt"], 220., Mark::Letters("TXT")),
    (&["json", "jsonc", "lock"], 50., Mark::Letters("{}")),
    (&["yml", "yaml"], 5., Mark::Letters("YML")),
    (&["toml", "ini", "conf", "cfg", "service"], 200., Mark::Letters("CF")),
    (&["xml", "svg"], 60., Mark::Letters("<>")),
    (&["sh", "bash", "zsh", "ps1", "bat", "cmd"], 130., Mark::Letters("$")),
    (&["sql", "db", "sqlite"], 270., Mark::Letters("SQL")),
    (&["pdf"], 20., Mark::Letters("PDF")),
    (&["log"], 170., Mark::Letters("LOG")),
    (
        &[
            "png", "jpg", "jpeg", "gif", "webp", "ico", "avif", "bmp", "tif", "tiff", "tga", "qoi",
        ],
        295.,
        Mark::Icon(Icon::Image),
    ),
    (
        &["zip", "gz", "tgz", "tar", "xz", "bz2", "zst", "7z", "rar"],
        60.,
        Mark::Letters("ZIP"),
    ),
    (&["pem", "key", "crt", "cer", "pub"], 80., Mark::Icon(Icon::Key)),
];

fn kind_of(name: &str) -> Option<(f32, Mark)> {
    let name = name.to_ascii_lowercase();
    if name.starts_with(".env") {
        return Some((0., Mark::Icon(Icon::Lock)));
    }
    let (_, ending) = name.rsplit_once('.')?;
    let (_, hue, mark) = KINDS.iter().find(|(endings, ..)| endings.contains(&ending))?;
    Some((*hue, *mark))
}

#[derive(IntoElement)]
pub struct FileBadge {
    hue: Option<f32>,
    mark: Mark,
    size: f32,
}

impl FileBadge {
    pub fn folder() -> Self {
        Self {
            hue: Some(230.),
            mark: Mark::Icon(Icon::Folder),
            size: 18.,
        }
    }

    pub fn file(name: &str) -> Self {
        let kind = kind_of(name);
        Self {
            hue: kind.map(|(hue, _)| hue),
            mark: kind.map_or(Mark::Icon(Icon::File), |(_, mark)| mark),
            size: 18.,
        }
    }

    pub fn link() -> Self {
        Self {
            hue: None,
            mark: Mark::Icon(Icon::Link),
            size: 18.,
        }
    }

    pub fn size(mut self, pixels: f32) -> Self {
        self.size = pixels;
        self
    }
}

impl RenderOnce for FileBadge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let (face, ink) = match self.hue {
            Some(hue) => (oklch(0.30, 0.09, hue), oklch(0.88, 0.10, hue)),
            None => (cx.colors().surface_3, cx.colors().text_2),
        };
        let scale = self.size / 18.;
        let badge = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(self.size))
            .rounded(px(4. * scale))
            .bg(face)
            .text_color(ink);
        match self.mark {
            Mark::Icon(glyph) => badge.child(icon(glyph).size(11. * scale)),
            Mark::Letters(letters) => {
                let size = if letters.len() > 2 { 7. } else { 9. };
                badge.child(
                    div()
                        .font_family(fonts::INTERFACE)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(size * scale))
                        .line_height(px(self.size))
                        .child(letters),
                )
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/file_badge.rs"]
mod tests;
