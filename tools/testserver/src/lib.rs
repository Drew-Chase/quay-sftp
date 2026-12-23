//! Servers on this computer only, for trying the app and for tests. Never put real files behind them.

mod answers;
mod contract;
mod ftp;
mod sample;
mod sftp;
mod shell;
mod ssh;

pub use answers::Answers;
pub use contract::check_remote_fs;
pub use ftp::{FtpServer, Security};
pub use sample::write_sample;
pub use ssh::SshServer;

pub const USER: &str = "demo";
pub const PASSWORD: &str = "demo";
/// This user is asked for the password and then for [`CODE`].
pub const CAREFUL_USER: &str = "careful";
pub const CODE: &str = "123456";
