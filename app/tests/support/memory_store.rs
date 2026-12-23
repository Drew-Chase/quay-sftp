use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use quay_storage::{SecretKey, SecretStore, StorageError};

#[derive(Clone, Default)]
pub struct MemoryStore {
    values: Arc<Mutex<HashMap<SecretKey, String>>>,
}

impl MemoryStore {
    pub fn values(&self) -> Vec<String> {
        self.values.lock().unwrap().values().cloned().collect()
    }
}

impl SecretStore for MemoryStore {
    fn get(&self, key: &SecretKey) -> Result<Option<String>, StorageError> {
        Ok(self.values.lock().unwrap().get(key).cloned())
    }

    fn set(&self, key: &SecretKey, value: &str) -> Result<(), StorageError> {
        self.values.lock().unwrap().insert(*key, value.to_owned());
        Ok(())
    }

    fn remove(&self, key: &SecretKey) -> Result<(), StorageError> {
        self.values.lock().unwrap().remove(key);
        Ok(())
    }

    fn persists(&self) -> bool {
        true
    }
}
