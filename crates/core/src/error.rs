use std::io;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0} does not exist on the server")]
    NotFound(String),
    #[error("the server denied permission for {0}")]
    PermissionDenied(String),
    #[error("{0} already exists")]
    AlreadyExists(String),
    #[error("\"{0}\" can't be used as a file name")]
    InvalidName(String),
    #[error("could not find or reach {host}: {reason}")]
    Unreachable { host: String, reason: String },
    #[error("the server did not accept the sign-in: {0}")]
    SignIn(String),
    #[error("the private key could not be used: {0}")]
    Key(String),
    #[error("the server's identity was not trusted, so nothing was sent to it")]
    Untrusted,
    #[error("the server did not answer in time")]
    TimedOut,
    #[error("the connection to the server was lost")]
    Disconnected,
    #[error("this server does not support {0}")]
    Unsupported(&'static str),
    #[error("the server answered: {0}")]
    Server(String),
    #[error("could not read or write the file on this computer: {0}")]
    Local(#[source] io::Error),
}

impl Error {
    /// Whether a new connection is needed before anything else can work.
    pub fn is_connection_loss(&self) -> bool {
        matches!(self, Self::Disconnected | Self::TimedOut | Self::Unreachable { .. })
    }
}
