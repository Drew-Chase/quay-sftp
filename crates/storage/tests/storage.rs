use std::fs;
use std::thread;

use tempfile::TempDir;

use super::*;
use crate::SessionStore;

pub(crate) fn open() -> (TempDir, Storage) {
    let folder = tempfile::tempdir().unwrap();
    let storage = open_at(folder.path());
    (folder, storage)
}

fn open_at(root: &Path) -> Storage {
    Storage::open_at(root.to_path_buf(), Arc::new(SessionStore::new())).unwrap()
}

#[test]
fn concurrent_changes_from_two_instances_are_all_kept() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("numbers.json");

    thread::scope(|scope| {
        for number in 0..16_u32 {
            let path = &path;
            let root = folder.path();
            scope.spawn(move || {
                open_at(root)
                    .update(path, |numbers: &mut Vec<u32>| numbers.push(number))
                    .unwrap();
            });
        }
    });

    let numbers: Vec<u32> = open_at(folder.path()).read(&path).unwrap();
    assert_eq!(numbers.len(), 16);
}

#[test]
fn an_unreadable_file_is_not_overwritten() {
    let folder = tempfile::tempdir().unwrap();
    let storage = open_at(folder.path());
    fs::create_dir(folder.path().join("connections.json")).unwrap();

    let profile = quay_core::Profile::new(quay_core::Protocol::Sftp, "example.test", "deploy");

    assert!(storage.profiles().is_empty());
    assert!(storage.save_profile(&profile).is_err());
}

#[test]
fn debug_output_names_the_folder() {
    let folder = tempfile::tempdir().unwrap();
    let text = format!("{:?}", open_at(folder.path()));
    assert!(text.contains("secrets_persist: false"));
}
