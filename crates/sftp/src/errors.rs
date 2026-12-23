use std::io;

use quay_core::Error;
use russh_sftp::client::error::Error as SftpError;
use russh_sftp::protocol::StatusCode;

pub(crate) fn ssh(error: russh::Error) -> Error {
    match error {
        russh::Error::Disconnect | russh::Error::HUP | russh::Error::SendError | russh::Error::RecvError => {
            Error::Disconnected
        }
        russh::Error::ConnectionTimeout | russh::Error::KeepaliveTimeout | russh::Error::InactivityTimeout => {
            Error::TimedOut
        }
        russh::Error::IO(_) => Error::Disconnected,
        other => Error::Server(other.to_string()),
    }
}

pub(crate) fn sftp(error: SftpError, path: &str, is_closed: bool) -> Error {
    if is_closed {
        return Error::Disconnected;
    }
    match error {
        SftpError::Status(status) => match status.status_code {
            StatusCode::NoSuchFile => Error::NotFound(path.to_owned()),
            StatusCode::PermissionDenied => Error::PermissionDenied(path.to_owned()),
            StatusCode::NoConnection | StatusCode::ConnectionLost => Error::Disconnected,
            StatusCode::OpUnsupported => Error::Unsupported("this action"),
            code if status.error_message.is_empty() => Error::Server(code.to_string()),
            _ => Error::Server(status.error_message),
        },
        SftpError::Timeout => Error::TimedOut,
        other => Error::Server(other.to_string()),
    }
}

pub(crate) fn stream(error: io::Error, path: &str, is_closed: bool) -> Error {
    match error.downcast::<SftpError>() {
        Ok(error) => sftp(error, path, is_closed),
        Err(_) if is_closed => Error::Disconnected,
        Err(error) if error.kind() == io::ErrorKind::TimedOut => Error::TimedOut,
        Err(error) => Error::Server(error.to_string()),
    }
}
