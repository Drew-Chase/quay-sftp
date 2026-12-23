use gpui_kit::{
    Action, App, KeyBinding, KeyBindingContextPredicate, Keystroke, MouseButton, NavigationDirection, NoAction,
    OperatingSystem, actions, component::kbd::Kbd,
};
use quay_ui::prelude::Icon;

actions!(
    quay,
    [
        OpenPalette,
        OpenSettings,
        CheckForUpdates,
        ImportSshConfig,
        Quit,
        Disconnect,
        GoBack,
        GoForward,
        GoUp,
        GoHome,
        EditPath,
        Refresh,
        NewFolder,
        NewFile,
        Rename,
        Delete,
        EditPermissions,
        CopyPath,
        SelectAll,
        ToggleFilter,
        ToggleHiddenFiles,
        UploadFiles,
        UploadFolder,
        Download,
        DownloadTo,
        BookmarkFolder,
        NewTab,
        CloseTab,
        NewTerminal,
        SaveFile,
        TogglePreview,
        TogglePlaces,
        ToggleLocalFiles,
        ToggleTransfers,
        ToggleTerminal,
        ResetLayout,
        NextPanel,
        PreviousPanel,
        NextPanelTab,
        PreviousPanelTab,
        CopySelection,
        PasteText,
    ]
);

/// The side buttons of a mouse, which go through the visited folders.
pub const BACK_BUTTON: MouseButton = MouseButton::Navigate(NavigationDirection::Back);
pub const FORWARD_BUTTON: MouseButton = MouseButton::Navigate(NavigationDirection::Forward);

/// The key contexts of the panels that have keys of their own.
pub const FILES: &str = "Files";
pub const TERMINAL: &str = "Terminal";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Anywhere,
    /// Only while connected.
    Workspace,
    /// The keys work only in lists of files, because text fields need them.
    Files,
}

pub struct Command {
    pub title: &'static str,
    pub icon: Icon,
    pub place: Place,
    pub shortcut: Option<&'static str>,
    pub action: Box<dyn Action>,
}

const SYSTEM: OperatingSystem = if cfg!(target_os = "macos") {
    OperatingSystem::Mac
} else if cfg!(target_os = "windows") {
    OperatingSystem::Windows
} else {
    OperatingSystem::Linux
};

impl Command {
    fn new(
        place: Place,
        title: &'static str,
        icon: Icon,
        shortcut: impl Into<Option<&'static str>>,
        action: impl Action,
    ) -> Self {
        Self {
            title,
            icon,
            place,
            shortcut: shortcut.into(),
            action: Box::new(action),
        }
    }

    pub fn keystroke(&self) -> Option<String> {
        let modifier = if cfg!(target_os = "macos") { "cmd" } else { "ctrl" };
        Some(self.shortcut?.replace("mod", modifier))
    }

    pub fn shortcut_text(&self) -> Option<String> {
        let keys = Keystroke::parse_with_os(&self.keystroke()?, SYSTEM).ok()?;
        Some(Kbd::format(&keys))
    }
}

pub fn shortcut_text(action: &dyn Action) -> Option<String> {
    let mut commands = all().into_iter();
    let command = commands.find(|command| command.action.partial_eq(action))?;
    command.shortcut_text()
}

pub fn all() -> Vec<Command> {
    use Place::{Anywhere, Files, Workspace};
    vec![
        Command::new(
            Anywhere,
            "Search commands and places",
            Icon::Search,
            "mod-p",
            OpenPalette,
        ),
        Command::new(Workspace, "Go to folder", Icon::FolderOpen, "mod-l", EditPath),
        Command::new(Workspace, "Back", Icon::Back, "alt-left", GoBack),
        Command::new(Workspace, "Forward", Icon::ChevronRight, "alt-right", GoForward),
        Command::new(Workspace, "Up one folder", Icon::Up, "alt-up", GoUp),
        Command::new(Workspace, "Go to the start folder", Icon::Folder, "alt-home", GoHome),
        Command::new(Workspace, "Refresh", Icon::Refresh, "f5", Refresh),
        Command::new(Workspace, "New folder", Icon::FolderPlus, "mod-shift-n", NewFolder),
        Command::new(Workspace, "New file", Icon::FilePlus, None, NewFile),
        Command::new(Files, "Rename", Icon::Edit, "f2", Rename),
        Command::new(Files, "Delete", Icon::Trash, "delete", Delete),
        Command::new(Workspace, "Change permissions", Icon::Lock, None, EditPermissions),
        Command::new(Files, "Copy path", Icon::Copy, "mod-shift-c", CopyPath),
        Command::new(Files, "Select all", Icon::Check, "mod-a", SelectAll),
        Command::new(Files, "Filter this folder", Icon::Filter, "mod-f", ToggleFilter),
        Command::new(
            Workspace,
            "Show or hide hidden files",
            Icon::File,
            "mod-shift-h",
            ToggleHiddenFiles,
        ),
        Command::new(Workspace, "Upload files", Icon::Upload, "mod-u", UploadFiles),
        Command::new(Workspace, "Upload a folder", Icon::Upload, None, UploadFolder),
        Command::new(Workspace, "Download", Icon::Download, "mod-d", Download),
        Command::new(
            Workspace,
            "Download to a folder",
            Icon::Download,
            "mod-shift-d",
            DownloadTo,
        ),
        Command::new(
            Workspace,
            "Bookmark this folder",
            Icon::Bookmark,
            "mod-shift-b",
            BookmarkFolder,
        ),
        Command::new(Workspace, "New folder tab", Icon::Plus, "mod-t", NewTab),
        Command::new(Workspace, "Close tab", Icon::Close, "mod-w", CloseTab),
        Command::new(Workspace, "New terminal", Icon::Terminal, "ctrl-shift-`", NewTerminal),
        Command::new(Workspace, "Save file", Icon::Save, "mod-s", SaveFile),
        Command::new(
            Workspace,
            "Show the preview or the source",
            Icon::Preview,
            "mod-shift-v",
            TogglePreview,
        ),
        Command::new(Workspace, "Show or hide places", Icon::Panels, "mod-b", TogglePlaces),
        Command::new(
            Workspace,
            "Show or hide local files",
            Icon::Device,
            "mod-shift-l",
            ToggleLocalFiles,
        ),
        Command::new(
            Workspace,
            "Show or hide transfers",
            Icon::Transfers,
            "mod-j",
            ToggleTransfers,
        ),
        Command::new(
            Workspace,
            "Show or hide the terminal",
            Icon::Terminal,
            "ctrl-`",
            ToggleTerminal,
        ),
        Command::new(Workspace, "Next panel", Icon::Panels, "f6", NextPanel),
        Command::new(Workspace, "Previous panel", Icon::Panels, "shift-f6", PreviousPanel),
        Command::new(Workspace, "Next tab", Icon::Panels, "ctrl-tab", NextPanelTab),
        Command::new(
            Workspace,
            "Previous tab",
            Icon::Panels,
            "ctrl-shift-tab",
            PreviousPanelTab,
        ),
        Command::new(Workspace, "Reset panel layout", Icon::Panels, None, ResetLayout),
        Command::new(Workspace, "Disconnect", Icon::LogOut, None, Disconnect),
        Command::new(Anywhere, "Settings", Icon::Settings, "mod-,", OpenSettings),
        Command::new(Anywhere, "Import from SSH config", Icon::Upload, None, ImportSshConfig),
        Command::new(Anywhere, "Check for updates", Icon::Download, None, CheckForUpdates),
        Command::new(Anywhere, "Quit", Icon::LogOut, "mod-q", Quit),
    ]
}

pub fn register(cx: &mut App) {
    for command in all() {
        let Some(keys) = command.keystroke() else { continue };
        let context = (command.place == Place::Files).then_some(FILES);
        bind(&keys, command.action, context, cx);
        if belongs_to_the_shell(&keys) {
            bind(&keys, Box::new(NoAction), Some(TERMINAL), cx);
        }
    }
    bind("backspace", Box::new(GoUp), Some(FILES), cx);
    let (copy, paste) = match cfg!(target_os = "macos") {
        true => ("cmd-c", "cmd-v"),
        false => ("ctrl-shift-c", "ctrl-shift-v"),
    };
    bind(copy, Box::new(CopySelection), Some(TERMINAL), cx);
    bind(paste, Box::new(PasteText), Some(TERMINAL), cx);
}

/// Programs in the terminal use Ctrl with a letter, such as Ctrl+W, and keys such as F5.
fn belongs_to_the_shell(keys: &str) -> bool {
    let letter = keys.strip_prefix("ctrl-").is_some_and(|key| {
        let mut characters = key.chars();
        characters.next().is_some_and(char::is_alphabetic) && characters.next().is_none()
    });
    letter || matches!(keys, "f5" | "alt-left" | "alt-right" | "alt-up")
}

fn bind(keys: &str, action: Box<dyn Action>, context: Option<&str>, cx: &mut App) {
    let context = context.and_then(|context| KeyBindingContextPredicate::parse(context).ok());
    match KeyBinding::load(keys, action, context.map(Into::into), false, None, cx) {
        Ok(binding) => cx.bind_keys([binding]),
        Err(error) => tracing::error!(%error, keys, "a shortcut could not be set up"),
    }
}

#[cfg(test)]
#[path = "../tests/commands.rs"]
mod tests;
