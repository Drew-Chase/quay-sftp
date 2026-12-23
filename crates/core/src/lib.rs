//! Types shared by every protocol. Nothing here talks to a server or to the interface.

mod connect;
mod copy;
mod entry;
mod error;
mod path;
mod permissions;
mod profile;
mod remote_fs;
mod remove;
mod replace;

pub use connect::{ConnectHandler, ConnectStep, Credentials, IdentityKind, Prompt, Secret, ServerIdentity};
pub use copy::{CopyError, copy};
pub use entry::{Entry, EntryKind};
pub use error::{Error, Result};
pub use path::RemotePath;
pub use permissions::Permissions;
pub use profile::{Auth, Profile, Protocol, Tag};
pub use remote_fs::{RemoteFs, RemoteReader, RemoteWriter};
pub use remove::remove_all;
pub use replace::replace_keeping_backup;
