use std::sync::Arc;

use gpui_kit::{
    AnyElement, App, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, Task, Window,
    base::dock::{Panel, PanelEvent},
    component::input::{EditorState, InputEvent},
    div,
    prelude::FluentBuilder,
    px,
};
use jiff::Timestamp;
use quay_core::{Error, RemoteFs, RemotePath, Result};
use quay_ui::{
    code_editor::{CodeEditor, editor_state, language_of},
    dock::PanelFace,
    empty_state::EmptyState,
    prelude::*,
    toast::{self, Toast},
};

use crate::format;
use crate::screens::dialogs::ConfirmDialog;
use crate::screens::sentence;
use crate::session::text_file::{Encoding, LARGEST, decode, encode};
use crate::session::{Session, SessionEvent};

pub enum DocumentEvent {
    /// Close the tab. Nothing in it is worth keeping any more.
    Close,
}

/// How the file looked on the server when it was read or saved last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    size: Option<u64>,
    modified: Option<Timestamp>,
}

enum Content {
    Loading,
    Refused(String),
    Text {
        editor: Entity<EditorState>,
        encoding: Encoding,
        saved: SharedString,
        is_dirty: bool,
    },
}

/// A file from the server in the code editor.
pub struct DocumentPanel {
    session: Entity<Session>,
    path: RemotePath,
    content: Content,
    stamp: Option<Stamp>,
    saving: Option<Task<()>>,
    focus: FocusHandle,
    _changes: Option<Subscription>,
}

impl EventEmitter<PanelEvent> for DocumentPanel {}
impl EventEmitter<DocumentEvent> for DocumentPanel {}

enum Saved {
    Done(Stamp),
    /// The file on the server isn't the one that was opened.
    Changed,
}

async fn stamp_of(fs: &dyn RemoteFs, path: &RemotePath) -> Result<Stamp> {
    let entry = fs.entry(path).await?;
    Ok(Stamp {
        size: entry.size,
        modified: entry.modified,
    })
}

async fn read(fs: Arc<dyn RemoteFs>, path: RemotePath) -> Result<(Vec<u8>, Stamp)> {
    let stamp = stamp_of(fs.as_ref(), &path).await?;
    if stamp.size.is_some_and(|size| size > LARGEST) {
        return Err(Error::Server(format!(
            "this file is larger than {}",
            format::size(LARGEST)
        )));
    }
    let mut bytes = Limited(Vec::new());
    fs.download(&path, 0, &mut bytes).await?;
    Ok((bytes.0, stamp))
}

/// Stops a download that turns out larger than the server said.
struct Limited(Vec<u8>);

impl tokio::io::AsyncWrite for Limited {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
        bytes: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        if self.0.len() + bytes.len() > LARGEST as usize {
            return std::task::Poll::Ready(Err(std::io::Error::other("the file is too large for the editor")));
        }
        self.0.extend_from_slice(bytes);
        std::task::Poll::Ready(Ok(bytes.len()))
    }

    fn poll_flush(
        self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::task::Poll::Ready(Ok(()))
    }

    fn poll_shutdown(
        self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::task::Poll::Ready(Ok(()))
    }
}

/// Writes in place, which keeps the file's owner, permissions and links.
async fn write(fs: Arc<dyn RemoteFs>, path: RemotePath, bytes: Vec<u8>, expected: Option<Stamp>) -> Result<Saved> {
    if let Some(expected) = expected {
        match stamp_of(fs.as_ref(), &path).await {
            Ok(found) if found != expected => return Ok(Saved::Changed),
            Ok(_) | Err(Error::NotFound(_)) => {}
            Err(error) => return Err(error),
        }
    }
    fs.upload(&path, 0, &mut bytes.as_slice()).await?;
    Ok(Saved::Done(stamp_of(fs.as_ref(), &path).await?))
}

impl DocumentPanel {
    pub fn new(session: Entity<Session>, path: RemotePath, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut panel = Self {
            session,
            path,
            content: Content::Loading,
            stamp: None,
            saving: None,
            focus: cx.focus_handle(),
            _changes: None,
        };
        panel.load(window, cx);
        panel
    }

    pub fn path(&self) -> &RemotePath {
        &self.path
    }

    pub fn is_changed(&self) -> bool {
        matches!(self.content, Content::Text { is_dirty: true, .. })
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.content = Content::Loading;
        let path = self.path.clone();
        let reading = self.session.read(cx).run(|fs| read(fs, path));
        self.saving = Some(cx.spawn_in(window, async move |panel, cx| {
            let outcome = reading.await;
            let _ = panel.update_in(cx, |panel, window, cx| {
                panel.saving = None;
                match outcome {
                    Ok((bytes, stamp)) => panel.show(bytes, stamp, window, cx),
                    Err(error) => {
                        panel.session.update(cx, |session, cx| session.heard(&error, cx));
                        panel.content = Content::Refused(sentence(&error.to_string()));
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn show(&mut self, bytes: Vec<u8>, stamp: Stamp, window: &mut Window, cx: &mut Context<Self>) {
        let (text, encoding) = match decode(bytes) {
            Ok(decoded) => decoded,
            Err(reason) => {
                self.content = Content::Refused(reason.to_owned());
                return;
            }
        };
        let saved = SharedString::from(text);
        let editor = editor_state(language_of(self.path.name()), saved.clone(), window, cx);
        let had_focus = self.focus.contains_focused(window, cx);
        if had_focus {
            editor.update(cx, |editor, cx| editor.focus(window, cx));
        }
        self._changes = Some(cx.subscribe(&editor, |panel, editor, event: &InputEvent, cx| {
            if let (InputEvent::Change, Content::Text { saved, is_dirty, .. }) = (event, &mut panel.content) {
                let editor = editor.read(cx);
                *is_dirty = editor.text().len() != saved.len() || editor.value() != *saved;
            }
            cx.notify();
        }));
        self.stamp = Some(stamp);
        self.content = Content::Text {
            editor,
            encoding,
            saved,
            is_dirty: false,
        };
    }

    /// Saves unless the file changed on the server, which is asked about first.
    pub fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.write(false, false, window, cx);
    }

    pub fn save_and_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.write(false, true, window, cx);
    }

    fn write(&mut self, overwrites: bool, then_closes: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Content::Text { editor, encoding, .. } = &self.content else {
            return;
        };
        if self.saving.is_some() {
            return;
        }
        let text = editor.read(cx).value();
        let bytes = encode(&text, *encoding);
        let expected = self.stamp.filter(|_| !overwrites);
        let path = self.path.clone();
        let writing = self.session.read(cx).run(|fs| write(fs, path, bytes, expected));
        self.saving = Some(cx.spawn_in(window, async move |panel, cx| {
            let outcome = writing.await;
            let _ = panel.update_in(cx, |panel, window, cx| {
                panel.saving = None;
                match outcome {
                    Ok(Saved::Done(stamp)) => panel.saved(text, stamp, then_closes, cx),
                    Ok(Saved::Changed) => panel.ask_about_change(then_closes, window, cx),
                    Err(error) => {
                        panel.session.update(cx, |session, cx| session.heard(&error, cx));
                        let message = format!(
                            "{} was not saved, and the copy on the server may be incomplete: {error}. Your text is still here.",
                            panel.path.name()
                        );
                        toast::show(Toast::error(message), cx);
                        // What is on the server now may be half of our own text.
                        panel.stamp = None;
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn saved(&mut self, text: SharedString, stamp: Stamp, then_closes: bool, cx: &mut Context<Self>) {
        self.stamp = Some(stamp);
        if let Content::Text {
            editor,
            saved,
            is_dirty,
            ..
        } = &mut self.content
        {
            *is_dirty = editor.read(cx).value() != text;
            *saved = text;
        }
        toast::show(Toast::success(format!("{} was saved", self.path.name())), cx);
        if let Some(folder) = self.path.parent() {
            self.session
                .update(cx, |_, cx| cx.emit(SessionEvent::RemoteChanged(folder)));
        }
        if then_closes && !self.is_changed() {
            cx.emit(DocumentEvent::Close);
        }
    }

    fn ask_about_change(&mut self, then_closes: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (overwriting, reloading) = (cx.weak_entity(), cx.weak_entity());
        ConfirmDialog::new(
            format!("{} changed on the server", self.path.name()),
            "Someone changed this file after you opened it. Overwriting loses their changes, and reloading loses yours.",
            "Overwrite",
        )
        .danger()
        .on_confirm(move |window, cx| {
            let _ = overwriting.update(cx, |panel, cx| panel.write(true, then_closes, window, cx));
        })
        .other("Reload", false, move |window, cx| {
            let _ = reloading.update(cx, |panel, cx| panel.load(window, cx));
        })
        .open(window, cx);
    }

    fn ask_before_closing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (saving, discarding) = (cx.weak_entity(), cx.weak_entity());
        ConfirmDialog::new(
            format!("Save changes to {}?", self.path.name()),
            "Closing without saving loses your changes.",
            "Save",
        )
        .on_confirm(move |window, cx| {
            let _ = saving.update(cx, |panel, cx| panel.save_and_close(window, cx));
        })
        .other("Discard", true, move |_, cx| {
            let _ = discarding.update(cx, |_, cx| cx.emit(DocumentEvent::Close));
        })
        .open(window, cx);
    }
}

impl Focusable for DocumentPanel {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.content {
            Content::Text { editor, .. } => editor.read(cx).focus_handle(cx),
            _ => self.focus.clone(),
        }
    }
}

impl Panel for DocumentPanel {
    fn panel_name(&self) -> &'static str {
        "Document"
    }
}

impl PanelFace for DocumentPanel {
    fn title(&self, _: &App) -> SharedString {
        self.path.name().to_owned().into()
    }

    fn mark(&self, _: &App) -> Option<Icon> {
        Some(Icon::Code)
    }

    fn is_dirty(&self, _: &App) -> bool {
        self.is_changed()
    }

    fn has_close_button(&self, _: &App) -> bool {
        true
    }

    fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.is_changed() {
            self.ask_before_closing(window, cx);
        }
        !self.is_changed()
    }
}

impl Render for DocumentPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content: AnyElement = match &self.content {
            Content::Loading => div()
                .p(px(18.))
                .child(note("Opening").color(cx.colors().text_3))
                .into_any_element(),
            Content::Refused(reason) => EmptyState::new(Icon::File, "This file can't be edited here")
                .text(reason.clone())
                .action(
                    Button::new("reload", "Try again")
                        .icon(Icon::Refresh)
                        .on_click(cx.listener(|panel, _, window, cx| panel.load(window, cx))),
                )
                .into_any_element(),
            Content::Text { editor, .. } => div()
                .flex()
                .flex_col()
                .size_full()
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .child(CodeEditor::new(editor, self.path.name().to_owned())),
                )
                .child(self.footer(cx))
                .into_any_element(),
        };
        div()
            .size_full()
            .bg(cx.colors().surface_0)
            .track_focus(&self.focus)
            .child(content)
    }
}

impl DocumentPanel {
    fn footer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = cx.colors();
        let Content::Text {
            editor,
            encoding,
            is_dirty,
            ..
        } = &self.content
        else {
            return line();
        };
        let position = editor.read(cx).cursor_position();
        let (status, ink) = match (self.saving.is_some(), is_dirty) {
            (true, _) => ("Saving", colors.warn),
            (false, true) => ("Modified locally", colors.accent),
            (false, false) => ("Saved", colors.ok),
        };
        let quiet = |text: String| code_small(text).color(colors.text_3);
        let text_encoding = if encoding.has_mark { "UTF-8 BOM" } else { "UTF-8" };
        let save = Button::new("save-file", "Save")
            .ghost()
            .on_click(cx.listener(|panel, _, window, cx| panel.save(window, cx)));
        line()
            .flex_none()
            .h(px(28.))
            .px(px(12.))
            .gap(px(12.))
            .overflow_hidden()
            .line_above(cx)
            .child(StatusDot::new(ink))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(quiet(format!("{status} · {}", self.path)).truncate()),
            )
            .when(*is_dirty, |footer| footer.child(save))
            .child(quiet(language_of(self.path.name()).to_owned()))
            .child(quiet(text_encoding.to_owned()))
            .child(quiet(encoding.line_ending.name().to_owned()))
            .child(quiet(format!(
                "Ln {}, Col {}",
                position.line + 1,
                position.character + 1
            )))
    }
}

/// Holds the editor's place in a layout while no file is open.
pub struct EditorPlace {
    focus: FocusHandle,
}

impl EventEmitter<PanelEvent> for EditorPlace {}

impl EditorPlace {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
        }
    }
}

impl Focusable for EditorPlace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for EditorPlace {
    fn panel_name(&self) -> &'static str {
        "Editor"
    }
}

impl PanelFace for EditorPlace {
    fn title(&self, _: &App) -> SharedString {
        "Editor".into()
    }

    fn mark(&self, _: &App) -> Option<Icon> {
        Some(Icon::Code)
    }

    fn has_close_button(&self, _: &App) -> bool {
        true
    }
}

impl Render for EditorPlace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(cx.colors().surface_0)
            .track_focus(&self.focus)
            .child(EmptyState::new(Icon::Code, "No file is open").text("Double-click a text file to edit it here."))
    }
}

#[cfg(test)]
#[path = "../../../tests/screens/workspace/document.rs"]
mod tests;
