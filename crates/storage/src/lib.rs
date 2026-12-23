//! What the app keeps on this computer. Every call may block, so none belongs on the UI thread.

mod data_dir;
mod error;
mod files;
mod layout;
mod profiles;
mod secrets;
mod settings;
mod storage;
mod trust;
mod window;

pub use data_dir::DATA_DIR_VARIABLE;
pub use error::StorageError;
pub use secrets::{KeychainStore, SECRETS_VARIABLE, SecretKey, SecretStore, SessionStore};
pub use settings::{FileView, Settings};
pub use storage::Storage;
pub use trust::Trust;
pub use uuid::Uuid;
pub use window::{WindowPlacement, WindowState};
