mod article;
mod opened;
mod pages;
mod scrolling;

use std::sync::Arc;

use gpui_kit::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, Styled, Subscription, Task, Window,
    base::dock::{Panel, PanelEvent},
    component::input::{EditorState, InputEvent},
    div,
    prelude::FluentBuilder,
    px,
};
use jiff::Timestamp;
use quay_core::{Error, RemoteFs, RemotePath, Result};
use quay_preview::{Kind, Picture, PreviewError};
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
use crate::session::text_file::{Encoding, encode};
use crate::session::{Session, SessionEvent};
use article::Article;
use opened::{Opened, largest};
use pages::PagesView;

pub enum DocumentEvent {
    /// Close the tab. Nothing in it is worth keeping any more.
    Close,
    /// Open another file of the same server, which a link leads to.
    Open(RemotePath),
}

/// A link to a file on the same server was clicked.
struct LinkEvent(RemotePath);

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
        preview: Option<Preview>,
    },
    Pages(Entity<PagesView>),
}

/// How a text file looks to its readers.
struct Preview {
    is_shown: bool,
    look: Look,
}

enum Look {
    /// Not drawn yet.
    Pending,
    Article(Entity<Article>),
    Drawing(Entity<PagesView>),
    Failed(PreviewError),
}

/// A file from the server, in the code editor or as a preview.
pub struct DocumentPanel {
    session: Entity<Session>,
    path: RemotePath,
    content: Content,
    stamp: Option<Stamp>,
    saving: Option<Task<()>>,
    focus: FocusHandle,
    drawing: Option<Task<()>>,
    _changes: Option<Subscription>,
    _links: Option<Subscription>,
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
    let largest = largest(path.name());
    if stamp.size.is_some_and(|size| size > largest) {
        return Err(Error::Server(format!(
            "this file is larger than {}",
            format::size(largest)
        )));
    }
    let mut bytes = Limited::new(largest);
    fs.download(&path, 0, &mut bytes).await?;
    Ok((bytes.into_bytes(), stamp))
}

/// Stops a download that turns out larger than the server said.
struct Limited {
    bytes: Vec<u8>,
    most: u64,
}

impl Limited {
    fn new(most: u64) -> Self {
        Self {
            bytes: Vec::new(),
            most,
        }
    }

    fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

impl tokio::io::AsyncWrite for Limited {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
        bytes: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        if (self.bytes.len() + bytes.len()) as u64 > self.most {
            return std::task::Poll::Ready(Err(std::io::Error::other("the file is too large to open")));
        }
        self.bytes.extend_from_slice(bytes);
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
            drawing: None,
            _changes: None,
            _links: None,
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
        let name = self.path.name().to_owned();
        self.saving = Some(cx.spawn_in(window, async move |panel, cx| {
            let outcome = match reading.await {
                Ok((bytes, stamp)) => {
                    let opening = cx.background_executor();
                    let opened = opening.spawn(async move { opened::open(&name, bytes) }).await;
                    Ok((opened, stamp))
                }
                Err(error) => Err(error),
            };
            let _ = panel.update_in(cx, |panel, window, cx| {
                panel.saving = None;
                match outcome {
                    Ok((Ok(opened), stamp)) => panel.show(opened, stamp, window, cx),
                    Ok((Err(reason), _)) => panel.content = Content::Refused(reason),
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

    fn show(&mut self, opened: Opened, stamp: Stamp, window: &mut Window, cx: &mut Context<Self>) {
        let had_focus = self.focus.contains_focused(window, cx);
        self.stamp = Some(stamp);
        let (text, encoding) = match opened {
            Opened::Text { text, encoding } => (text, encoding),
            Opened::Picture(picture) => {
                self.content = Content::Pages(cx.new(|cx| PagesView::picture(picture, cx)));
                return self.settle(had_focus, window, cx);
            }
            Opened::Pdf(pdf) => {
                self.content = Content::Pages(cx.new(|cx| PagesView::pdf(pdf, cx)));
                return self.settle(had_focus, window, cx);
            }
        };
        let saved = SharedString::from(text);
        let editor = editor_state(language_of(self.path.name()), saved.clone(), window, cx);
        self._changes = Some(cx.subscribe(&editor, |panel, editor, event: &InputEvent, cx| {
            if let (InputEvent::Change, Content::Text { saved, is_dirty, .. }) = (event, &mut panel.content) {
                let editor = editor.read(cx);
                *is_dirty = editor.text().len() != saved.len() || editor.value() != *saved;
            }
            cx.notify();
        }));
        let has_preview = Kind::of(self.path.name()).is_some_and(Kind::is_text);
        self.content = Content::Text {
            editor,
            encoding,
            saved,
            is_dirty: false,
            preview: has_preview.then_some(Preview {
                is_shown: true,
                look: Look::Pending,
            }),
        };
        self.draw_preview(window, cx);
        self.settle(had_focus, window, cx);
    }

    /// Moves the focus to the new content if the panel had it.
    fn settle(&self, had_focus: bool, window: &mut Window, cx: &mut Context<Self>) {
        if had_focus {
            self.focus_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    /// Changes between the text of a file and how it looks to its readers.
    pub fn toggle_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Content::Text {
            preview: Some(preview), ..
        } = &mut self.content
        else {
            return;
        };
        preview.is_shown = !preview.is_shown;
        let had_focus = self.focus.contains_focused(window, cx);
        self.draw_preview(window, cx);
        self.settle(had_focus, window, cx);
    }

    /// Brings the preview up to date with the text in the editor.
    fn draw_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Content::Text {
            editor,
            preview: Some(preview),
            ..
        } = &mut self.content
        else {
            return;
        };
        if !preview.is_shown {
            return;
        }
        let text = editor.read(cx).value();
        if Kind::of(self.path.name()) == Some(Kind::Drawing) {
            let drawing = cx.background_executor().spawn(async move { Picture::draw(&text) });
            self.drawing = Some(cx.spawn_in(window, async move |panel, cx| {
                let drawn = drawing.await;
                let _ = panel.update_in(cx, |panel, window, cx| panel.show_drawing(drawn, window, cx));
            }));
            return;
        }
        if let Look::Article(article) = &preview.look {
            return article.update(cx, |article, cx| article.set_text(&text, cx));
        }
        let article = cx.new(|cx| Article::new(&self.session, &self.path, &text, window, cx));
        self._links = Some(cx.subscribe(&article, |_, _, LinkEvent(path), cx| {
            cx.emit(DocumentEvent::Open(path.clone()));
        }));
        preview.look = Look::Article(article);
    }

    fn show_drawing(
        &mut self,
        drawn: std::result::Result<Picture, PreviewError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let had_focus = self.focus.contains_focused(window, cx);
        if let Content::Text {
            preview: Some(preview), ..
        } = &mut self.content
        {
            preview.look = match drawn {
                Ok(picture) => Look::Drawing(cx.new(|cx| PagesView::picture(picture, cx))),
                Err(error) => Look::Failed(error),
            };
        }
        self.settle(had_focus, window, cx);
    }

    /// The picture or PDF on the screen.
    fn pages(&self) -> Option<&Entity<PagesView>> {
        match &self.content {
            Content::Pages(pages) => Some(pages),
            Content::Text {
                preview:
                    Some(Preview {
                        is_shown: true,
                        look: Look::Drawing(pages),
                    }),
                ..
            } => Some(pages),
            _ => None,
        }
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
            Content::Text {
                preview: Some(Preview { is_shown: true, look }),
                ..
            } => match look {
                Look::Article(article) => article.focus_handle(cx),
                Look::Drawing(pages) => pages.focus_handle(cx),
                Look::Pending | Look::Failed(_) => self.focus.clone(),
            },
            Content::Text { editor, .. } => editor.read(cx).focus_handle(cx),
            Content::Pages(pages) => pages.focus_handle(cx),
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

    fn mark(&self, cx: &App) -> Option<Icon> {
        let pages = self.pages().map(|pages| pages.read(cx).mark());
        Some(pages.unwrap_or(Icon::Code))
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
            Content::Refused(reason) => EmptyState::new(Icon::File, "This file can't be shown here")
                .text(reason.clone())
                .action(
                    Button::new("reload", "Try again")
                        .icon(Icon::Refresh)
                        .on_click(cx.listener(|panel, _, window, cx| panel.load(window, cx))),
                )
                .into_any_element(),
            Content::Text { editor, preview, .. } => {
                let shown = preview.as_ref().filter(|preview| preview.is_shown);
                let view = match shown.map(|preview| &preview.look) {
                    None => CodeEditor::new(editor, self.path.name().to_owned()).into_any_element(),
                    Some(Look::Pending) => div().into_any_element(),
                    Some(Look::Article(article)) => article.clone().into_any_element(),
                    Some(Look::Drawing(pages)) => pages.clone().into_any_element(),
                    Some(Look::Failed(error)) => EmptyState::new(Icon::Image, "This drawing has no preview")
                        .text(error.to_string())
                        .into_any_element(),
                };
                framed(view, self.footer(cx).into_any_element())
            }
            Content::Pages(pages) => {
                let view = pages.clone().into_any_element();
                framed(view, self.pages_footer(cx).into_any_element())
            }
        };
        div()
            .size_full()
            .bg(cx.colors().surface_0)
            .track_focus(&self.focus)
            .child(content)
    }
}

fn framed(view: AnyElement, footer: AnyElement) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .size_full()
        .child(div().flex_1().min_h_0().child(view))
        .child(footer)
        .into_any_element()
}

fn footer_line(cx: &App) -> gpui_kit::Div {
    line()
        .flex_none()
        .h(px(30.))
        .px(px(12.))
        .gap(px(12.))
        .overflow_hidden()
        .line_above(cx)
}

impl DocumentPanel {
    fn pages_footer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let quiet = |text: String| code_small(text).color(cx.colors().text_3);
        let description = self.pages().map(|pages| pages.read(cx).description());
        let text = format!("{} · {}", description.unwrap_or_default(), self.path);
        footer_line(cx)
            .child(div().flex_1().min_w_0().child(quiet(text).truncate()))
            .children(self.zoom_controls(cx))
    }

    fn zoom_controls(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let pages = self.pages()?;
        let (percent, fits) = (pages.read(cx).percent(), pages.read(cx).fits());
        let on = |run: fn(&mut PagesView, &mut Context<PagesView>)| {
            let pages = pages.clone();
            move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut App| pages.update(cx, run)
        };
        let shown = code_small(format!("{percent}%")).color(cx.colors().text_2);
        Some(
            line()
                .flex_none()
                .gap(px(4.))
                .child(
                    IconButton::new("zoom-out", Icon::Minus, "Zoom out")
                        .small()
                        .on_click(on(PagesView::zoom_out)),
                )
                .child(div().w(px(40.)).text_center().child(shown))
                .child(
                    IconButton::new("zoom-in", Icon::Plus, "Zoom in")
                        .small()
                        .on_click(on(PagesView::zoom_in)),
                )
                .child(
                    IconButton::new("zoom-fit", Icon::Zoom, "Fit to the panel")
                        .small()
                        .selected(fits)
                        .on_click(on(PagesView::fit)),
                )
                .child(
                    IconButton::new("zoom-natural", Icon::Image, "Actual size")
                        .small()
                        .selected(!fits && percent == 100)
                        .on_click(on(PagesView::natural_size)),
                ),
        )
    }

    fn footer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = cx.colors();
        let Content::Text {
            editor,
            encoding,
            is_dirty,
            preview,
            ..
        } = &self.content
        else {
            return line();
        };
        let shows_preview = preview.as_ref().is_some_and(|preview| preview.is_shown);
        let switch = preview.is_some().then(|| {
            let (mark, label) = match shows_preview {
                true => (Icon::Code, "Edit the source"),
                false => (Icon::Preview, "Show the preview"),
            };
            IconButton::new("toggle-preview", mark, label)
                .small()
                .on_click(cx.listener(|panel, _, window, cx| panel.toggle_preview(window, cx)))
        });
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
        footer_line(cx)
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
            .when(!shows_preview, |footer| {
                footer.child(quiet(format!(
                    "Ln {}, Col {}",
                    position.line + 1,
                    position.character + 1
                )))
            })
            .children(self.zoom_controls(cx))
            .children(switch)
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
            .child(
                EmptyState::new(Icon::Code, "No file is open").text("Double-click a file to edit or preview it here."),
            )
    }
}

#[cfg(test)]
#[path = "../../../tests/screens/workspace/document.rs"]
mod tests;
