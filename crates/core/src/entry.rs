use jiff::Timestamp;

use crate::{Permissions, path::is_plain_name};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    Folder,
    File,
    /// A link, and whether it leads to a folder.
    Link {
        to_folder: bool,
    },
    Other,
}

/// One file or folder in a listing. Servers leave out what they don't know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub kind: EntryKind,
    pub size: Option<u64>,
    pub modified: Option<Timestamp>,
    pub permissions: Option<Permissions>,
    pub owner: Option<String>,
}

impl Entry {
    pub fn new(name: impl Into<String>, kind: EntryKind) -> Self {
        Self {
            name: name.into(),
            kind,
            size: None,
            modified: None,
            permissions: None,
            owner: None,
        }
    }

    /// Whether opening it shows a folder.
    pub fn is_folder(&self) -> bool {
        matches!(self.kind, EntryKind::Folder | EntryKind::Link { to_folder: true })
    }

    pub fn extension(&self) -> Option<&str> {
        self.name.rsplit_once('.').map(|(_, extension)| extension)
    }

    /// Whether the name is one a well-behaved server would list. Others are dropped from listings.
    pub fn has_plain_name(&self) -> bool {
        is_plain_name(&self.name)
    }
}
