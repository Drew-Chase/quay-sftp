use std::path::PathBuf;

use serde_json::Value;

use crate::{Storage, StorageError};

const FILE: &str = "layout.json";

impl Storage {
    /// How the panels were arranged when the app last closed.
    pub fn layout(&self) -> Option<Value> {
        self.read(&self.layout_file())
    }

    pub fn save_layout(&self, layout: &Value) -> Result<(), StorageError> {
        self.write(&self.layout_file(), layout)
    }

    fn layout_file(&self) -> PathBuf {
        self.file(FILE)
    }
}

#[cfg(test)]
#[path = "../tests/layout.rs"]
mod tests;
