use crate::{Error, RemoteFs, RemotePath, Result};

/// Moves `from` over `to` on servers that refuse to rename onto a name that is taken.
///
/// The old file is set aside first and put back when the move fails, so there is always a copy of it.
pub async fn replace_keeping_backup(fs: &dyn RemoteFs, from: &RemotePath, to: &RemotePath) -> Result<()> {
    match fs.entry(to).await {
        Err(Error::NotFound(_)) => return fs.rename(from, to).await,
        Err(error) => return Err(error),
        Ok(_) => {}
    }
    let folder = to.parent().unwrap_or_else(RemotePath::root);
    let backup = folder.join(&format!(".{}.{}.quay-old", to.name(), uuid::Uuid::new_v4().simple()))?;
    fs.rename(to, &backup).await?;
    if let Err(error) = fs.rename(from, to).await {
        fs.rename(&backup, to).await?;
        return Err(error);
    }
    fs.remove_file(&backup).await
}
