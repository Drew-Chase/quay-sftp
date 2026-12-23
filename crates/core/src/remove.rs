use crate::{Entry, EntryKind, RemoteFs, RemotePath, Result};

/// Removes an entry and everything inside it. Links are removed, and what they lead to stays.
pub async fn remove_all(fs: &dyn RemoteFs, folder: &RemotePath, entry: &Entry) -> Result<()> {
    let path = folder.join(&entry.name)?;
    if entry.kind != EntryKind::Folder {
        return fs.remove_file(&path).await;
    }
    let mut waiting = vec![path];
    let mut emptied = Vec::new();
    while let Some(folder) = waiting.pop() {
        for entry in fs.list(&folder).await? {
            let path = folder.join(&entry.name)?;
            match entry.kind {
                EntryKind::Folder => waiting.push(path),
                _ => fs.remove_file(&path).await?,
            }
        }
        emptied.push(folder);
    }
    for folder in emptied.iter().rev() {
        fs.remove_folder(folder).await?;
    }
    Ok(())
}
