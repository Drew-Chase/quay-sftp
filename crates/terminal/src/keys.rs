use alacritty_terminal::term::TermMode;

/// A key press. `name` is the lower-case name, such as `a`, `enter`, `up` or `f5`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Key<'a> {
    pub name: &'a str,
    /// What the key types, when it types anything.
    pub text: Option<&'a str>,
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
}

impl Key<'_> {
    pub(crate) fn encode(&self, mode: TermMode) -> Option<Vec<u8>> {
        if let Some(bytes) = self.special(mode) {
            return Some(bytes);
        }
        if self.control {
            let byte = control_byte(self.name)?;
            return Some(self.with_alt(&[byte]));
        }
        let text = self.text.filter(|text| !text.is_empty())?;
        Some(self.with_alt(text.as_bytes()))
    }

    fn with_alt(&self, bytes: &[u8]) -> Vec<u8> {
        let escape: &[u8] = if self.alt { b"\x1b" } else { b"" };
        [escape, bytes].concat()
    }

    fn special(&self, mode: TermMode) -> Option<Vec<u8>> {
        let plain: &[u8] = match self.name {
            "enter" => b"\r",
            "escape" => b"\x1b",
            "tab" if self.shift => return Some(b"\x1b[Z".to_vec()),
            "tab" => b"\t",
            "backspace" if self.control => b"\x08",
            "backspace" => b"\x7f",
            _ => return self.function(mode),
        };
        Some(self.with_alt(plain))
    }

    /// Arrows and the like carry their modifiers as a number, as xterm does.
    fn function(&self, mode: TermMode) -> Option<Vec<u8>> {
        let modifiers = 1 + u8::from(self.shift) + 2 * u8::from(self.alt) + 4 * u8::from(self.control);
        let has_modifiers = modifiers > 1;
        let letter = match self.name {
            "up" => Some('A'),
            "down" => Some('B'),
            "right" => Some('C'),
            "left" => Some('D'),
            "end" => Some('F'),
            "home" => Some('H'),
            _ => None,
        };
        if let Some(letter) = letter {
            let text = match (has_modifiers, mode.contains(TermMode::APP_CURSOR)) {
                (true, _) => format!("\x1b[1;{modifiers}{letter}"),
                (false, true) => format!("\x1bO{letter}"),
                (false, false) => format!("\x1b[{letter}"),
            };
            return Some(text.into_bytes());
        }
        let first = match self.name {
            "f1" => Some('P'),
            "f2" => Some('Q'),
            "f3" => Some('R'),
            "f4" => Some('S'),
            _ => None,
        };
        if let Some(letter) = first {
            let text = match has_modifiers {
                true => format!("\x1b[1;{modifiers}{letter}"),
                false => format!("\x1bO{letter}"),
            };
            return Some(text.into_bytes());
        }
        let number = match self.name {
            "insert" => 2,
            "delete" => 3,
            "pageup" => 5,
            "pagedown" => 6,
            "f5" => 15,
            "f6" => 17,
            "f7" => 18,
            "f8" => 19,
            "f9" => 20,
            "f10" => 21,
            "f11" => 23,
            "f12" => 24,
            _ => return None,
        };
        let text = match has_modifiers {
            true => format!("\x1b[{number};{modifiers}~"),
            false => format!("\x1b[{number}~"),
        };
        Some(text.into_bytes())
    }
}

fn control_byte(name: &str) -> Option<u8> {
    match name.as_bytes() {
        [letter @ b'a'..=b'z'] => Some(letter - b'a' + 1),
        [b'@' | b'2'] | b"space" => Some(0),
        [b'[' | b'3'] => Some(0x1b),
        [b'\\' | b'4'] => Some(0x1c),
        [b']' | b'5'] => Some(0x1d),
        [b'^' | b'6'] => Some(0x1e),
        [b'_' | b'-' | b'/' | b'7'] => Some(0x1f),
        [b'?' | b'8'] => Some(0x7f),
        _ => None,
    }
}
