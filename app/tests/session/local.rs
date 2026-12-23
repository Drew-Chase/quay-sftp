use super::*;

#[test]
fn folders_and_files_are_told_apart() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("folder")).unwrap();
    fs::write(root.path().join("file.txt"), "12345").unwrap();
    let entries = list(root.path()).unwrap();
    let find = |name: &str| entries.iter().find(|entry| entry.name == name).unwrap();
    assert_eq!(find("folder").kind, EntryKind::Folder);
    assert_eq!(find("file.txt").size, Some(5));
    assert!(find("file.txt").modified.is_some());
}

#[test]
fn renaming_never_replaces_a_file() {
    let root = tempfile::tempdir().unwrap();
    let (one, two) = (root.path().join("one"), root.path().join("two"));
    fs::write(&one, "1").unwrap();
    fs::write(&two, "2").unwrap();
    assert!(rename(&one, &two).is_err());
    assert_eq!(fs::read(&two).unwrap(), b"2");
    rename(&one, &root.path().join("ONE")).unwrap();
}
