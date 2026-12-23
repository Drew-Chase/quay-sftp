use std::fs;

use serde_json::json;

use super::*;
use crate::storage::tests::open;

#[test]
fn defaults_are_safe() {
    let (_folder, storage) = open();
    let settings = storage.settings();
    assert!(settings.confirm_deletion);
    assert_eq!(settings, Settings::default());
}

#[test]
fn saved_settings_come_back() {
    let (_folder, storage) = open();
    let settings = Settings {
        file_view: FileView::Grid,
        code_font_size: 16,
        ..Settings::default()
    };

    storage.save_settings(&settings).unwrap();

    assert_eq!(storage.settings(), settings);
}

#[test]
fn unknown_fields_survive_a_save() {
    let (folder, storage) = open();
    let path = folder.path().join("settings.json");
    let written = json!({"version": 1, "data": {"future": [1], "check_for_updates": false}});
    fs::write(&path, written.to_string()).unwrap();

    let settings = storage.settings();
    assert!(!settings.check_for_updates);
    storage.save_settings(&settings).unwrap();

    let stored: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(stored["data"]["future"], json!([1]));
}

#[test]
fn saving_over_a_corrupt_file_keeps_a_copy() {
    let (folder, storage) = open();
    fs::write(folder.path().join("settings.json"), "nonsense").unwrap();

    storage.save_settings(&Settings::default()).unwrap();

    let bad = folder.path().join("settings.json.bad");
    assert_eq!(fs::read_to_string(bad).unwrap(), "nonsense");
    assert_eq!(storage.settings(), Settings::default());
}
