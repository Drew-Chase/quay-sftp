use quay_core::Protocol;

use super::*;
use crate::commands;

#[test]
fn only_general_commands_are_offered_without_a_server() {
    let commands = commands::all();
    let labels = |connected| -> Vec<_> {
        let items = command_items(&commands, connected).into_iter();
        items.map(|item| item.label).collect()
    };
    assert!(labels(false).contains(&"Settings".to_owned()));
    assert!(!labels(false).contains(&"New folder".to_owned()));
    assert_eq!(labels(true).len(), commands.len());
}

#[test]
fn typed_paths_can_be_opened() {
    let item = typed_folder(" /srv/../etc ").unwrap();
    assert_eq!(item.target, Target::Folder(RemotePath::new("/etc")));
    assert!(typed_folder("etc").is_none());
}

#[test]
fn connections_are_found_by_name_and_address() {
    let mut profile = Profile::new(Protocol::Sftp, "files.example.com", "me");
    profile.name = "Work".to_owned();
    let items = connection_items(&[profile]);
    assert_eq!(items[0].search, "Work me@files.example.com");
}
