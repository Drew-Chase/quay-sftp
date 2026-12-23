use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::data_dir::data_dir;
use crate::files::atomic::create_private_dir;
use crate::files::lock::DirLock;
use crate::files::versioned;
use crate::secrets::preferred_store;
use crate::{SecretStore, StorageError};

pub struct Storage {
    root: PathBuf,
    secrets: Arc<dyn SecretStore>,
}

impl Storage {
    pub fn open() -> Result<Self, StorageError> {
        Self::open_at(data_dir()?, preferred_store())
    }

    pub fn open_at(root: PathBuf, secrets: Arc<dyn SecretStore>) -> Result<Self, StorageError> {
        create_private_dir(&root).map_err(StorageError::io(&root))?;
        Ok(Self { root, secrets })
    }

    pub fn secrets(&self) -> &dyn SecretStore {
        self.secrets.as_ref()
    }

    pub(crate) fn file(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    pub(crate) fn lock(&self) -> Result<DirLock, StorageError> {
        DirLock::acquire(&self.root).map_err(StorageError::io(&self.root))
    }

    pub(crate) fn read<T: DeserializeOwned>(&self, path: &Path) -> Option<T> {
        let _lock = self.lock().ok();
        versioned::load(path).unwrap_or_else(|error| {
            tracing::warn!(%error, "using defaults");
            None
        })
    }

    pub(crate) fn write<T: Serialize>(&self, path: &Path, data: &T) -> Result<(), StorageError> {
        let _lock = self.lock()?;
        versioned::store(path, data)
    }

    pub(crate) fn update<T>(&self, path: &Path, change: impl FnOnce(&mut T)) -> Result<(), StorageError>
    where
        T: Default + Serialize + DeserializeOwned,
    {
        let _lock = self.lock()?;
        let mut data = versioned::load(path)?.unwrap_or_default();
        change(&mut data);
        versioned::store(path, &data)
    }
}

impl fmt::Debug for Storage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Storage")
            .field("root", &self.root)
            .field("secrets_persist", &self.secrets.persists())
            .finish()
    }
}

#[cfg(test)]
#[path = "../tests/storage.rs"]
pub(crate) mod tests;
