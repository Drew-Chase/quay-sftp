use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use gpui_kit::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, ImageCacheError, ImageSource,
    InteractiveElement, IntoElement, KeyDownEvent, ListOffset, ParentElement, Render, RenderImage, SharedString,
    Styled, Task, Window,
    component::text::{TextView, TextViewState},
    div, px,
};
use quay_core::{RemoteFs, RemotePath};
use quay_preview::{Kind, Picture};

use super::scrolling::Scroll;
use super::{Limited, LinkEvent};
use crate::session::Session;

const LARGEST_PICTURE: usize = 16 * 1024 * 1024;
/// A page with more pictures shows the names of the rest.
const MOST_PICTURES: usize = 100;

type Pictures = Arc<Mutex<HashMap<String, Option<Arc<RenderImage>>>>>;

/// Markdown or HTML as formatted text. Only pictures from the same server are shown: fetching others would tell their
/// owner who reads the file.
pub struct Article {
    text: Entity<TextViewState>,
    is_html: bool,
    folder: RemotePath,
    pictures: Pictures,
    wanted: async_channel::Sender<String>,
    _loading: Task<()>,
}

impl EventEmitter<LinkEvent> for Article {}

impl Article {
    pub fn new(
        session: &Entity<Session>,
        path: &RemotePath,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let is_html = Kind::of(path.name()) == Some(Kind::Html);
        let folder = path.parent().unwrap_or_else(RemotePath::root);
        let (wanted, asked) = async_channel::unbounded::<String>();
        let (session, beside) = (session.clone(), folder.clone());
        let loading = cx.spawn_in(window, async move |article, cx| {
            while let Ok(link) = asked.recv().await {
                let Some(picture) = load_picture(&link, &beside, &session, cx).await else {
                    continue;
                };
                let shown = article.update_in(cx, |article, _, cx| article.show(link, picture, cx));
                if shown.is_err() {
                    return;
                }
            }
        });
        let text = cx.new(|cx| {
            let state = match is_html {
                true => TextViewState::html(without_head(text), cx),
                false => TextViewState::markdown(text, cx),
            };
            state.scrollable(true)
        });
        Self {
            text,
            is_html,
            folder,
            pictures: Pictures::default(),
            wanted,
            _loading: loading,
        }
    }

    pub fn set_text(&self, text: &str, cx: &mut App) {
        let text = if self.is_html { without_head(text) } else { text };
        self.text.update(cx, |state, cx| state.set_text(text, cx));
    }

    fn show(&mut self, link: String, picture: Picture, cx: &mut Context<Self>) {
        let image = Arc::new(RenderImage::new(picture.frames));
        let mut pictures = self.pictures.lock().unwrap_or_else(PoisonError::into_inner);
        pictures.insert(link, Some(image));
        drop(pictures);
        // Lines around the picture have to make room for it.
        self.text.update(cx, |text, cx| text.invalidate_inline_layout(cx));
        cx.notify();
    }

    fn picture_source(&self) -> impl Fn(&gpui_kit::SharedUri) -> ImageSource + Send + Sync + 'static {
        let (pictures, wanted) = (self.pictures.clone(), self.wanted.clone());
        move |link| {
            let link = link.to_string();
            let mut pictures = pictures.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(Some(image)) = pictures.get(&link) {
                return ImageSource::Render(image.clone());
            }
            if !pictures.contains_key(&link) && pictures.len() < MOST_PICTURES {
                pictures.insert(link.clone(), None);
                let _ = wanted.try_send(link);
            }
            // The text shows the picture's description instead.
            ImageSource::Custom(Arc::new(|_, _| {
                Some(Err(ImageCacheError::Asset("this picture is not shown".into())))
            }))
        }
    }

    fn follow(&mut self, link: &str, cx: &mut Context<Self>) {
        let is_address = ["http://", "https://", "mailto:"].iter().any(|start| {
            let beginning = link.get(..start.len());
            beginning.is_some_and(|beginning| beginning.eq_ignore_ascii_case(start))
        });
        if is_address {
            cx.open_url(link);
        } else if let Some(path) = beside(&self.folder, link) {
            cx.emit(LinkEvent(path));
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let list = self.text.read(cx).list_state().clone();
        let page = list.viewport_bounds().size.height;
        match Scroll::of(&event.keystroke, page) {
            Some(Scroll::By(_, down)) if down != px(0.) => list.scroll_by(down),
            Some(Scroll::ToStart) => list.scroll_to(ListOffset::default()),
            Some(Scroll::ToEnd) => list.scroll_to_end(),
            _ => return,
        }
        cx.stop_propagation();
        self.text.update(cx, |_, cx| cx.notify());
    }
}

async fn load_picture(
    link: &str,
    folder: &RemotePath,
    session: &Entity<Session>,
    cx: &mut gpui_kit::AsyncWindowContext,
) -> Option<Picture> {
    let (name, bytes) = if let Some(data) = link.strip_prefix("data:") {
        let (_, encoded) = data.split_once(";base64,")?;
        if encoded.len() > LARGEST_PICTURE {
            return None;
        }
        (String::new(), BASE64_STANDARD.decode(encoded.trim()).ok()?)
    } else {
        let path = beside(folder, link)?;
        let name = path.name().to_owned();
        let reading = session.read_with(cx, |session, _| session.run(|fs| read_picture(fs, path)));
        (name, reading.await.ok()?)
    };
    let decoding = cx.background_executor().spawn(async move {
        match std::str::from_utf8(&bytes) {
            Ok(text) if text.contains("<svg") => Picture::draw(text).ok().map(Picture::at_natural_size),
            _ => Picture::decode(&name, &bytes).ok(),
        }
    });
    decoding.await
}

async fn read_picture(fs: Arc<dyn RemoteFs>, path: RemotePath) -> quay_core::Result<Vec<u8>> {
    let mut bytes = Limited::new(LARGEST_PICTURE as u64);
    fs.download(&path, 0, &mut bytes).await?;
    Ok(bytes.into_bytes())
}

/// Leaves out the title and styles of a page, which are not part of what it says.
fn without_head(html: &str) -> &str {
    let lower = html.to_ascii_lowercase();
    lower.find("</head>").map_or(html, |end| &html[end + "</head>".len()..])
}

/// The file on the same server that a link means, or nothing for links to other places.
fn beside(folder: &RemotePath, link: &str) -> Option<RemotePath> {
    let end = link.find(['#', '?']).unwrap_or(link.len());
    let link = unescaped(&link[..end]);
    let names_a_scheme = link.split('/').next().is_some_and(|start| start.contains(':'));
    if link.is_empty() || link.starts_with("//") || names_a_scheme {
        return None;
    }
    Some(match link.starts_with('/') {
        true => RemotePath::new(&link),
        false => RemotePath::new(&format!("{folder}/{link}")),
    })
}

/// Turns `%20` and the like back into characters.
fn unescaped(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let [first, others @ ..] = rest {
        let code = others.get(..2).filter(|_| *first == b'%');
        let code = code.and_then(|digits| std::str::from_utf8(digits).ok());
        match code.and_then(|digits| u8::from_str_radix(digits, 16).ok()) {
            Some(byte) => {
                bytes.push(byte);
                rest = &others[2..];
            }
            None => {
                bytes.push(*first);
                rest = others;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

impl Focusable for Article {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.text.read(cx).focus_handle().clone()
    }
}

impl Render for Article {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let article = cx.weak_entity();
        let follow = move |link: &SharedString, _: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut App| {
            let _ = article.update(cx, |article, cx| article.follow(link, cx));
        };
        div().size_full().on_key_down(cx.listener(Self::on_key)).child(
            TextView::new(&self.text)
                .scrollable(true)
                .selectable(true)
                .image_source(self.picture_source())
                .on_link_click(follow)
                .size_full()
                .px(px(28.))
                .py(px(20.)),
        )
    }
}

#[cfg(test)]
#[path = "../../../../tests/screens/workspace/article.rs"]
mod tests;
