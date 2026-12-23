use quay_core::{Profile, RemotePath};
use quay_storage::Uuid;
use quay_ui::prelude::Icon;

use crate::commands::{Command, Place};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Places,
    Connections,
    Commands,
}

impl Group {
    pub fn title(self) -> &'static str {
        match self {
            Self::Places => "Places",
            Self::Connections => "Connections",
            Self::Commands => "Commands",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Folder(RemotePath),
    Connection(Uuid),
    /// The position in the list of commands.
    Command(usize),
}

#[derive(Clone, Debug)]
pub struct Item {
    pub group: Group,
    pub target: Target,
    pub label: String,
    pub detail: String,
    pub icon: Icon,
    pub search: String,
}

pub fn folder_items(folders: &[RemotePath]) -> Vec<Item> {
    let item = |folder: &RemotePath| Item {
        group: Group::Places,
        target: Target::Folder(folder.clone()),
        label: folder.to_string(),
        detail: String::new(),
        icon: Icon::Folder,
        search: folder.to_string(),
    };
    folders.iter().map(item).collect()
}

pub fn connection_items(profiles: &[Profile]) -> Vec<Item> {
    let item = |profile: &Profile| Item {
        group: Group::Connections,
        target: Target::Connection(profile.id),
        label: profile.title().to_owned(),
        detail: profile.address(),
        icon: Icon::Server,
        search: format!("{} {}", profile.title(), profile.address()),
    };
    profiles.iter().map(item).collect()
}

/// Commands about a server are left out while there is none.
pub fn command_items(commands: &[Command], is_connected: bool) -> Vec<Item> {
    let mut items = Vec::new();
    for (index, command) in commands.iter().enumerate() {
        if command.place != Place::Anywhere && !is_connected {
            continue;
        }
        items.push(Item {
            group: Group::Commands,
            target: Target::Command(index),
            label: command.title.to_owned(),
            detail: command.shortcut_text().unwrap_or_default(),
            icon: command.icon,
            search: command.title.to_owned(),
        });
    }
    items
}

/// A path that was typed, to go to directly.
pub fn typed_folder(query: &str) -> Option<Item> {
    let query = query.trim();
    query.starts_with('/').then(|| {
        let folder = RemotePath::new(query);
        Item {
            group: Group::Places,
            label: format!("Go to {folder}"),
            detail: String::new(),
            icon: Icon::FolderOpen,
            // The search text is the query itself, so that it always matches.
            search: query.to_owned(),
            target: Target::Folder(folder),
        }
    })
}

#[cfg(test)]
#[path = "../../../tests/screens/palette/items.rs"]
mod tests;
