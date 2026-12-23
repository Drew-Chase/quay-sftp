use quay_core::{EntryKind, Error, RemoteFs, RemotePath, remove_all};

fn at(path: &str) -> RemotePath {
    RemotePath::new(path)
}

async fn read(fs: &dyn RemoteFs, path: &str, offset: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    fs.download(&at(path), offset, &mut bytes).await.unwrap();
    bytes
}

/// What every protocol has to do the same way. `fs` serves the sample files and panics name what went wrong.
///
/// # Panics
///
/// When `fs` doesn't keep a promise of [`RemoteFs`].
pub async fn check_remote_fs(fs: &dyn RemoteFs) {
    lists_and_describes(fs).await;
    refuses_what_it_should(fs).await;
    copies_files(fs).await;
    changes_names(fs).await;
    removes_full_folders(fs).await;
    fs.check().await.unwrap();
}

async fn lists_and_describes(fs: &dyn RemoteFs) {
    assert!(fs.home().await.unwrap().as_str().starts_with('/'));
    let entries = fs.list(&at("/srv/api")).await.unwrap();
    let find = |name: &str| entries.iter().find(|entry| entry.name == name).unwrap();
    assert_eq!(find("src").kind, EntryKind::Folder);
    assert_eq!(find("backup.tar.gz").size, Some(24 * 1024 * 1024));
    assert!(find(".env").modified.is_some(), "hidden files are listed");
    assert!(fs.entry(&at("/srv/api")).await.unwrap().is_folder());
    assert_eq!(fs.entry(&at("/srv/api/deploy.sh")).await.unwrap().name, "deploy.sh");
}

async fn refuses_what_it_should(fs: &dyn RemoteFs) {
    let missing = at("/srv/nothing here");
    assert!(matches!(fs.entry(&missing).await, Err(Error::NotFound(_))));
    assert!(fs.list(&missing).await.is_err());
    assert!(fs.download(&missing, 0, &mut Vec::new()).await.is_err());
    let taken = at("/srv/api/README.md");
    assert!(matches!(fs.create_file(&taken).await, Err(Error::AlreadyExists(_))));
    assert!(matches!(
        fs.create_folder(&at("/srv/api")).await,
        Err(Error::AlreadyExists(_))
    ));
    let renamed = fs.rename(&at("/srv/api/deploy.sh"), &taken).await;
    assert!(matches!(renamed, Err(Error::AlreadyExists(_))));
    assert!(fs.remove_folder(&at("/srv/api")).await.is_err(), "a full folder stays");
}

async fn copies_files(fs: &dyn RemoteFs) {
    let folder = at("/srv/new folder");
    fs.create_folder(&folder).await.unwrap();
    let path = "/srv/new folder/números ; 1.bin";
    let bytes: Vec<u8> = (0..3_000_000_u32).map(|number| (number >> 3) as u8).collect();
    fs.upload(&at(path), 0, &mut bytes.as_slice()).await.unwrap();
    assert!(read(fs, path, 0).await == bytes, "the copy is the same");
    assert!(
        read(fs, path, 2_999_990).await == bytes[2_999_990..],
        "reading starts at an offset"
    );
    fs.upload(&at(path), 3_000_000, &mut b"more".as_slice()).await.unwrap();
    assert_eq!(read(fs, path, 2_999_999).await, [&bytes[2_999_999..], b"more"].concat());
    fs.upload(&at(path), 0, &mut b"short".as_slice()).await.unwrap();
    assert_eq!(
        read(fs, path, 0).await,
        b"short",
        "an old file is cut to the new length"
    );
    fs.remove_file(&at(path)).await.unwrap();
    fs.remove_folder(&folder).await.unwrap();
    assert!(fs.list(&folder).await.is_err());
}

async fn changes_names(fs: &dyn RemoteFs) {
    let (one, two) = (at("/srv/one.txt"), at("/srv/two.txt"));
    fs.create_file(&one).await.unwrap();
    assert_eq!(fs.entry(&one).await.unwrap().size, Some(0));
    fs.rename(&one, &two).await.unwrap();
    fs.upload(&one, 0, &mut b"new".as_slice()).await.unwrap();
    fs.replace(&one, &two).await.unwrap();
    assert_eq!(read(fs, "/srv/two.txt", 0).await, b"new");
    fs.remove_file(&two).await.unwrap();
    let left = fs.list(&at("/srv")).await.unwrap();
    assert_eq!(left.len(), 1, "no backup is left behind: {left:?}");
}

async fn removes_full_folders(fs: &dyn RemoteFs) {
    for folder in ["/srv/old", "/srv/old/a", "/srv/old/a/b"] {
        fs.create_folder(&at(folder)).await.unwrap();
    }
    fs.create_file(&at("/srv/old/a/b/file")).await.unwrap();
    fs.create_file(&at("/srv/old/file")).await.unwrap();
    let old = fs.entry(&at("/srv/old")).await.unwrap();
    remove_all(fs, &at("/srv"), &old).await.unwrap();
    assert!(matches!(fs.entry(&at("/srv/old")).await, Err(Error::NotFound(_))));
    assert!(fs.entry(&at("/srv/api")).await.is_ok(), "the neighbors stay");
}
