use std::fs;

use serde_json::json;

use crate::storage::tests::open;

#[test]
fn a_layout_comes_back() {
    let (_folder, storage) = open();
    assert_eq!(storage.layout(), None);
    storage.save_layout(&json!({"a": 1})).unwrap();
    assert_eq!(storage.layout(), Some(json!({"a": 1})));
}

#[test]
fn a_layout_with_another_version_is_ignored() {
    let (folder, storage) = open();
    fs::write(folder.path().join("layout.json"), r#"{"version":9,"data":{}}"#).unwrap();
    assert_eq!(storage.layout(), None);
}
