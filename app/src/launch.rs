use std::ffi::OsString;

pub const USAGE: &str = "\
Usage: quay-sftp

  -V, --version  Print the version
  -h, --help     Print this help";

#[derive(Debug, PartialEq, Eq)]
pub enum Launch {
    ShowVersion,
    ShowUsage,
    Open,
    Refuse(String),
}

impl Launch {
    pub fn from_arguments(mut arguments: impl Iterator<Item = OsString>) -> Self {
        let Some(argument) = arguments.next() else {
            return Self::Open;
        };
        match argument.to_str() {
            Some("--version" | "-V") => Self::ShowVersion,
            Some("--help" | "-h") => Self::ShowUsage,
            _ => Self::Refuse(format!("Unknown argument {}.", argument.to_string_lossy())),
        }
    }
}

#[cfg(test)]
#[path = "../tests/launch.rs"]
mod tests;
