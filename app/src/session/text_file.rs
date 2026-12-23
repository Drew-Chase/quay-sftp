/// The largest file the editor opens.
pub const LARGEST: u64 = 5 * 1024 * 1024;
const BYTE_ORDER_MARK: &str = "\u{feff}";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEnding {
    Unix,
    Windows,
    /// Both kinds. Every line keeps its own.
    Mixed,
}

impl LineEnding {
    pub fn name(self) -> &'static str {
        match self {
            Self::Unix => "LF",
            Self::Windows => "CRLF",
            Self::Mixed => "Mixed",
        }
    }
}

/// How a text file is written, apart from its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Encoding {
    pub has_mark: bool,
    pub line_ending: LineEnding,
}

/// Turns the bytes of a file into text for the editor. Files that saving would damage are refused.
pub fn decode(bytes: Vec<u8>) -> Result<(String, Encoding), &'static str> {
    if bytes.contains(&0) {
        return Err("This is not a text file.");
    }
    let text = String::from_utf8(bytes).map_err(|_| "This file is not UTF-8 text, so saving it could damage it.")?;
    let (has_mark, text) = match text.strip_prefix(BYTE_ORDER_MARK) {
        Some(rest) => (true, rest.to_owned()),
        None => (false, text),
    };
    let lines = text.matches('\n').count();
    let windows_lines = text.matches("\r\n").count();
    let only_whole = text.matches('\r').count() == windows_lines;
    let line_ending = match (windows_lines, lines) {
        (0, _) if only_whole => LineEnding::Unix,
        (windows, all) if windows == all && only_whole => LineEnding::Windows,
        _ => LineEnding::Mixed,
    };
    let text = match line_ending {
        LineEnding::Windows => text.replace("\r\n", "\n"),
        _ => text,
    };
    Ok((text, Encoding { has_mark, line_ending }))
}

pub fn encode(text: &str, encoding: Encoding) -> Vec<u8> {
    let mark = if encoding.has_mark { BYTE_ORDER_MARK } else { "" };
    let text = match encoding.line_ending {
        // Pasted text may bring its own carriage returns.
        LineEnding::Windows => text.replace("\r\n", "\n").replace('\n', "\r\n"),
        _ => text.to_owned(),
    };
    [mark.as_bytes(), text.as_bytes()].concat()
}

#[cfg(test)]
#[path = "../../tests/session/text_file.rs"]
mod tests;
