use gpui_kit::{Action, App, Context, Div, Entity, InteractiveElement, MouseButton, Window};

use super::Workspace;
use super::arrangement::Slot;
use super::files::FilesPanel;
use super::layouts::Preset;
use crate::commands::*;
use crate::overlay;

type OnFiles = fn(&mut FilesPanel, &mut Window, &mut Context<FilesPanel>);
type OnWorkspace = fn(&mut Workspace, &mut Window, &mut Context<Workspace>);

/// Handles the commands about the open server. Those about files go to the folder tab that was used last.
pub fn with_commands(root: Div, workspace: &Entity<Workspace>) -> Div {
    let root = files::<GoBack>(root, workspace, |files, _, cx| files.go_back(cx));
    let root = files::<GoForward>(root, workspace, |files, _, cx| files.go_forward(cx));
    let root = on_button(root, BACK_BUTTON, workspace, |files, _, cx| files.go_back(cx));
    let root = on_button(root, FORWARD_BUTTON, workspace, |files, _, cx| files.go_forward(cx));
    let root = files::<GoUp>(root, workspace, |files, _, cx| files.go_up(cx));
    let root = files::<GoHome>(root, workspace, |files, _, cx| files.go_home(cx));
    let root = files::<Refresh>(root, workspace, |files, _, cx| files.reload(cx));
    let root = files::<NewFolder>(root, workspace, FilesPanel::new_folder);
    let root = files::<NewFile>(root, workspace, FilesPanel::new_file);
    let root = files::<Rename>(root, workspace, FilesPanel::rename);
    let root = files::<Delete>(root, workspace, FilesPanel::delete);
    let root = files::<EditPermissions>(root, workspace, FilesPanel::edit_permissions);
    let root = files::<CopyPath>(root, workspace, |files, _, cx| files.copy_path(cx));
    let root = files::<SelectAll>(root, workspace, |files, _, cx| files.select_all(cx));
    let root = files::<ToggleFilter>(root, workspace, FilesPanel::toggle_filter);
    let root = files::<UploadFiles>(root, workspace, FilesPanel::upload_files);
    let root = files::<UploadFolder>(root, workspace, FilesPanel::upload_folder);
    let root = files::<Download>(root, workspace, FilesPanel::download);
    let root = files::<DownloadTo>(root, workspace, FilesPanel::download_to);
    let root = on::<EditPath>(root, workspace, |workspace, window, cx| {
        workspace.address.update(cx, |address, cx| address.edit(window, cx));
    });
    let root = on::<BookmarkFolder>(root, workspace, |workspace, _, cx| workspace.bookmark(cx));
    let root = on::<NewTab>(root, workspace, |workspace, window, cx| {
        let home = workspace.session.read(cx).home().clone();
        workspace.open_tab(workspace.active_files, home, window, cx);
    });
    let root = on::<CloseTab>(root, workspace, Workspace::close_focused);
    let root = on::<NewTerminal>(root, workspace, |workspace, window, cx| {
        workspace.open_terminal(None, window, cx)
    });
    let root = on::<SaveFile>(root, workspace, Workspace::save_file);
    let root = on::<TogglePreview>(root, workspace, Workspace::toggle_preview);
    let root = on::<ToggleHiddenFiles>(root, workspace, |workspace, _, cx| {
        workspace.state.settings.update(cx, |settings, cx| {
            settings.change(|settings| settings.show_hidden_files = !settings.show_hidden_files, cx);
        });
    });
    let root = on::<TogglePlaces>(root, workspace, |workspace, window, cx| {
        workspace.toggle(Slot::Places, window, cx)
    });
    let root = on::<ToggleLocalFiles>(root, workspace, |workspace, window, cx| {
        workspace.toggle(Slot::Local, window, cx)
    });
    let root = on::<ToggleTransfers>(root, workspace, |workspace, window, cx| {
        workspace.toggle(Slot::Transfers, window, cx);
    });
    let root = on::<ToggleTerminal>(root, workspace, Workspace::toggle_terminals);
    let root = on::<NextPanel>(root, workspace, |workspace, window, cx| {
        workspace.step_panel(true, window, cx)
    });
    let root = on::<PreviousPanel>(root, workspace, |workspace, window, cx| {
        workspace.step_panel(false, window, cx)
    });
    let root = on::<NextPanelTab>(root, workspace, |workspace, window, cx| {
        workspace.step_tab(true, window, cx)
    });
    let root = on::<PreviousPanelTab>(root, workspace, |workspace, window, cx| {
        workspace.step_tab(false, window, cx)
    });
    on::<ResetLayout>(root, workspace, |workspace, window, cx| {
        workspace.use_preset(Preset::FilesOnly, window, cx);
    })
}

fn on<A: Action>(root: Div, workspace: &Entity<Workspace>, run: OnWorkspace) -> Div {
    let workspace = workspace.clone();
    root.on_action(move |_: &A, window: &mut Window, cx: &mut App| {
        if !overlay::is_open(cx) {
            workspace.update(cx, |workspace, cx| run(workspace, window, cx));
        }
    })
}

fn files<A: Action>(root: Div, workspace: &Entity<Workspace>, run: OnFiles) -> Div {
    let workspace = workspace.clone();
    root.on_action(move |_: &A, window: &mut Window, cx: &mut App| on_files(&workspace, run, window, cx))
}

fn on_button(root: Div, button: MouseButton, workspace: &Entity<Workspace>, run: OnFiles) -> Div {
    let workspace = workspace.clone();
    root.on_mouse_down(button, move |_, window, cx| on_files(&workspace, run, window, cx))
}

fn on_files(workspace: &Entity<Workspace>, run: OnFiles, window: &mut Window, cx: &mut App) {
    if overlay::is_open(cx) {
        return;
    }
    if let Some(files) = workspace.read(cx).active_files() {
        files.update(cx, |files, cx| run(files, window, cx));
    }
}
