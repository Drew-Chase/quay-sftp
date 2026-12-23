use std::io;

use quay_core::Error;
use suppaftp::FtpError;

pub(crate) fn ftp(error: FtpError, path: &str) -> Error {
    match error {
        FtpError::ConnectionError(error) => stream(&error),
        FtpError::UnexpectedResponse(response) => {
            let text = String::from_utf8_lossy(&response.body);
            reply(response.status.code(), text.trim(), path)
        }
        FtpError::DataConnectionAlreadyOpen => Error::Disconnected,
        other => Error::Server(other.to_string()),
    }
}

pub(crate) fn stream(error: &io::Error) -> Error {
    match error.kind() {
        io::ErrorKind::TimedOut => Error::TimedOut,
        _ => Error::Disconnected,
    }
}

/// FTP has one code for most refusals, so the server's words decide which it was.
fn reply(code: u32, text: &str, path: &str) -> Error {
    let words = text.to_lowercase();
    let says = |options: &[&str]| options.iter().any(|option| words.contains(option));
    match code {
        421 | 425 | 426 => Error::Disconnected,
        500 | 502 | 504 => Error::Unsupported("this action"),
        530 | 532 => Error::SignIn(text.to_owned()),
        _ if says(&["denied", "permission", "not permitted", "forbidden"]) => Error::PermissionDenied(path.to_owned()),
        _ if says(&["no such", "not found", "not exist", "doesn't exist", "cannot find"]) => {
            Error::NotFound(path.to_owned())
        }
        _ if says(&["exists"]) => Error::AlreadyExists(path.to_owned()),
        _ => Error::Server(text.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_is_told_apart_by_its_words() {
        let kind = |code, text| reply(code, text, "/a");
        assert!(matches!(
            kind(550, "550 /a: No such file or directory"),
            Error::NotFound(_)
        ));
        assert!(matches!(
            kind(550, "550 Permission denied."),
            Error::PermissionDenied(_)
        ));
        assert!(matches!(kind(550, "550 /a: File exists"), Error::AlreadyExists(_)));
        assert!(matches!(kind(550, "550 File does not exist"), Error::NotFound(_)));
        assert!(matches!(kind(552, "552 Quota exceeded"), Error::Server(_)));
        assert!(matches!(kind(421, "421 Timeout."), Error::Disconnected));
    }
}
