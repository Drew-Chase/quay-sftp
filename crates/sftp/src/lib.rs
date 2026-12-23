//! SSH connections: signing in, files over SFTP, and a shell.

mod client;
mod connection;
mod errors;
mod files;
mod owners;
mod shell;
mod sign_in;
mod ssh_config;

pub use connection::SftpConnection;
pub use shell::{Shell, ShellEvent, ShellInput};
pub use sign_in::key_needs_passphrase;
pub use ssh_config::{ConfiguredServer, Reader, read_ssh_config};
