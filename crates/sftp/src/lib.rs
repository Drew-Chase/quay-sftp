//! SSH connections: signing in, files over SFTP, and a shell.

mod client;
mod connection;
mod errors;
mod files;
mod owners;
mod shell;
mod sign_in;

pub use connection::SftpConnection;
pub use shell::{Shell, ShellEvent, ShellInput};
pub use sign_in::key_needs_passphrase;
