use std::fs;

use quay_core::Protocol;

use super::*;
use crate::storage::tests::open;

#[test]
fn saving_again_replaces_a_connection() {
    let (_folder, storage) = open();
    let mut profile = Profile::new(Protocol::Sftp, "one.test", "deploy");
    storage.save_profile(&profile).unwrap();
    storage
        .save_profile(&Profile::new(Protocol::Ftp, "two.test", "deploy"))
        .unwrap();
    "renamed".clone_into(&mut profile.name);
    storage.save_profile(&profile).unwrap();
    let hosts: Vec<_> = storage
        .profiles()
        .iter()
        .map(|saved| saved.title().to_owned())
        .collect();
    assert_eq!(hosts, ["renamed", "two.test"]);
    storage
        .change_profile(profile.id, |profile| profile.favorite = true)
        .unwrap();
    assert!(storage.profiles()[0].favorite);
}

#[test]
fn a_password_never_reaches_a_file_and_leaves_with_its_connection() {
    let (folder, storage) = open();
    let profile = Profile::new(Protocol::Sftp, "one.test", "deploy");
    storage.save_profile(&profile).unwrap();
    storage.save_password(profile.id, &Secret::new("hunter2")).unwrap();
    assert_eq!(storage.password(profile.id).unwrap(), Some(Secret::new("hunter2")));
    for file in fs::read_dir(folder.path()).unwrap() {
        let text = fs::read_to_string(file.unwrap().path()).unwrap_or_default();
        assert!(!text.contains("hunter2"));
    }
    storage.remove_profile(profile.id).unwrap();
    assert_eq!(storage.password(profile.id).unwrap(), None);
    assert!(storage.profiles().is_empty());
}
