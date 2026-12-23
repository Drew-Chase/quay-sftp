use std::fs;
use std::io;
use std::path::Path;

use jiff::Timestamp;
use quay_core::{Entry, EntryKind};

/// Lists a folder on this computer. Names that aren't valid Unicode are left out.
pub fn list(folder: &Path) -> io::Result<Vec<Entry>> {
    let entries = fs::read_dir(folder)?.filter_map(Result::ok);
    Ok(entries.filter_map(|entry| describe(&entry)).collect())
}

fn describe(found: &fs::DirEntry) -> Option<Entry> {
    let name = found.file_name().into_string().ok()?;
    let is_link = found.file_type().ok()?.is_symlink();
    let details = match is_link {
        true => fs::metadata(found.path()).ok(),
        false => found.metadata().ok(),
    };
    let is_folder = details.as_ref().is_some_and(fs::Metadata::is_dir);
    let kind = match (is_link, is_folder) {
        (true, to_folder) => EntryKind::Link { to_folder },
        (false, true) => EntryKind::Folder,
        (false, false) => EntryKind::File,
    };
    let mut entry = Entry::new(name, kind);
    if let Some(details) = details {
        entry.size = (!is_folder).then_some(details.len());
        entry.modified = details.modified().ok().and_then(|time| Timestamp::try_from(time).ok());
    }
    Some(entry)
}

/// Renames without ever replacing something else.
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let only_changes_case = from.parent() == to.parent()
        && from.file_name().map(|name| name.to_ascii_lowercase())
            == to.file_name().map(|name| name.to_ascii_lowercase());
    if !only_changes_case && fs::symlink_metadata(to).is_ok() {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "the name is taken"));
    }
    fs::rename(from, to)
}

#[cfg(test)]
#[path = "../../tests/session/local.rs"]
mod tests;
