use std::fmt;

/// Unix permission bits, without the file type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Permissions(u32);

impl Permissions {
    pub const fn from_mode(mode: u32) -> Self {
        Self(mode & 0o7777)
    }

    pub const fn mode(self) -> u32 {
        self.0
    }

    pub const fn contains(self, bits: u32) -> bool {
        self.0 & bits == bits
    }

    pub const fn with(self, bits: u32, on: bool) -> Self {
        Self::from_mode(if on { self.0 | bits } else { self.0 & !bits })
    }

    /// Only the owner may open it, so it probably holds a secret.
    pub const fn is_private(self) -> bool {
        self.0 & 0o077 == 0
    }

    pub fn from_octal(text: &str) -> Option<Self> {
        let is_octal = (3..=4).contains(&text.len()) && text.bytes().all(|digit| (b'0'..=b'7').contains(&digit));
        is_octal
            .then(|| u32::from_str_radix(text, 8).ok().map(Self::from_mode))
            .flatten()
    }

    pub fn octal(self) -> String {
        format!("{:03o}", self.0)
    }
}

impl fmt::Display for Permissions {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (shift, special, mark) in [(6, 0o4000, 's'), (3, 0o2000, 's'), (0, 0o1000, 't')] {
            let bits = self.0 >> shift;
            let run = match (bits & 1 != 0, self.0 & special != 0) {
                (true, true) => mark,
                (false, true) => mark.to_ascii_uppercase(),
                (true, false) => 'x',
                (false, false) => '-',
            };
            let read = if bits & 4 != 0 { 'r' } else { '-' };
            let write = if bits & 2 != 0 { 'w' } else { '-' };
            write!(formatter, "{read}{write}{run}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../tests/permissions.rs"]
mod tests;
