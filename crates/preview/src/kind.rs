use image::ImageFormat;

/// What a file can be shown as, judged by its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Picture,
    /// A picture that is written as text.
    Drawing,
    Pdf,
    Markdown,
    Html,
}

impl Kind {
    pub fn of(name: &str) -> Option<Self> {
        let (_, ending) = name.rsplit_once('.')?;
        let ending = ending.to_ascii_lowercase();
        match ending.as_str() {
            "svg" => Some(Self::Drawing),
            "pdf" => Some(Self::Pdf),
            "md" | "markdown" | "mdown" | "mkd" => Some(Self::Markdown),
            "html" | "htm" | "xhtml" => Some(Self::Html),
            _ => ImageFormat::from_extension(ending)
                .is_some_and(|format| format.reading_enabled())
                .then_some(Self::Picture),
        }
    }

    /// Whether the file itself is text that can also be edited.
    pub fn is_text(self) -> bool {
        matches!(self, Self::Drawing | Self::Markdown | Self::Html)
    }
}
