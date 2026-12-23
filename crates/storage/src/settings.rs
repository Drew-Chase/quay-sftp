use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::files::versioned;
use crate::{Storage, StorageError};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub code_font_size: u16,
    pub reduce_motion: bool,
    pub system_window_frame: bool,
    pub show_hidden_files: bool,
    pub confirm_deletion: bool,
    pub file_view: FileView,
    pub transfers_at_once: usize,
    /// Where downloads go. The system's download folder when missing.
    pub download_folder: Option<PathBuf>,
    pub local_bookmarks: Vec<PathBuf>,
    pub check_for_updates: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            code_font_size: 12,
            reduce_motion: false,
            system_window_frame: false,
            show_hidden_files: true,
            confirm_deletion: true,
            file_view: FileView::default(),
            transfers_at_once: 3,
            download_folder: None,
            local_bookmarks: Vec::new(),
            check_for_updates: true,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileView {
    #[default]
    List,
    Grid,
    Tree,
}

impl Storage {
    pub fn settings(&self) -> Settings {
        self.read(&self.settings_file()).unwrap_or_default()
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), StorageError> {
        let path = self.settings_file();
        let _lock = self.lock()?;
        versioned::load::<Settings>(&path)?;
        let mut stored: Map<String, Value> = versioned::load(&path)?.unwrap_or_default();
        let known = serde_json::to_value(settings).map_err(|source| StorageError::Encode {
            path: path.clone(),
            source,
        })?;
        if let Value::Object(known) = known {
            stored.extend(known);
        }
        versioned::store(&path, &stored)
    }

    fn settings_file(&self) -> PathBuf {
        self.file("settings.json")
    }
}

#[cfg(test)]
#[path = "../tests/settings.rs"]
mod tests;
