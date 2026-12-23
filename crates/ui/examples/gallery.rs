//! Shows every control of the interface library: `just gallery`.

use gpui_kit::{
    App, AppContext, Bounds, Context, Entity, EventEmitter, FocusHandle, Focusable, IntoElement, ParentElement, Render,
    SharedString, Styled, Window, WindowBounds, WindowOptions,
    base::dock::{DockLayout, Panel, PanelEvent},
    component::input::{EditorState, InputState},
    div, px, size,
};
use quay_ui::{
    code_editor::{CodeEditor, editor_state, language_of},
    dock::{self, DockStage, PanelFace, TabMenus},
    empty_state::EmptyState,
    file_badge::FileBadge,
    frame,
    icon::IconAssets,
    layout::Notice,
    prelude::*,
    progress::ProgressBar,
    segmented::SegmentedControl,
    select::Select,
    text_field::{password_state, text_state},
    toast::{self, Toast},
    toggle::{Checkbox, Switch},
};

const SAMPLE: &str = "// server.ts\nimport { Hono } from \"hono\";\n\nconst app = new Hono();\n\napp.get(\"/health\", (c) => c.json({ ok: true }));\n";

struct Controls {
    host: Entity<InputState>,
    password: Entity<InputState>,
    protocol: usize,
    is_on: bool,
    focus: FocusHandle,
}

impl Render for Controls {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.colors();
        let buttons = line()
            .child(Button::new("new", "New").icon(Icon::Plus))
            .child(Button::new("connect", "Connect").icon(Icon::Plug).primary())
            .child(Button::new("delete", "Delete").icon(Icon::Trash).danger())
            .child(Button::new("cancel", "Cancel").ghost())
            .child(Button::new("off", "Disabled").disabled(true))
            .child(IconButton::new("refresh", Icon::Refresh, "Refresh"))
            .child(IconButton::new("list", Icon::List, "List").selected(true));
        let protocol = SegmentedControl::new("protocol", "Protocol", Some(self.protocol))
            .choice("SFTP")
            .choice("FTP")
            .choice("FTPS")
            .on_select(cx.listener(|controls, index, _, cx| {
                controls.protocol = *index;
                cx.notify();
            }));
        let change = cx.listener(|controls, is_on, _, cx| {
            controls.is_on = *is_on;
            toast::show(Toast::success("The setting was changed"), cx);
            cx.notify();
        });
        let badges = [
            "a.js", "b.ts", "c.py", "d.md", "e.json", "f.png", "g.zip", ".env", "h.sql", "i",
        ];
        column()
            .size_full()
            .gap(px(14.))
            .p(px(16.))
            .child(title("Quay"))
            .child(heading("Heading"))
            .child(body("Body text").color(colors.text_2))
            .child(buttons)
            .child(protocol)
            .child(Field::new("Host", TextField::new(&self.host).icon(Icon::Server)).hint("A name or an address"))
            .child(Field::new("Password", TextField::new(&self.password).password()).error(Some("Too short")))
            .child(Select::new("size", "Size", Some(1)).options(["Small", "Medium", "Large"]))
            .child(
                line()
                    .gap(px(16.))
                    .child(
                        Switch::new("switch", self.is_on)
                            .label("Hidden files")
                            .on_change(change),
                    )
                    .child(Checkbox::new("check", true).label("Remember")),
            )
            .child(
                line()
                    .child(FileBadge::folder())
                    .children(badges.map(FileBadge::file))
                    .child(Chip::new("production").color(colors.danger))
                    .child(StatusDot::new(colors.ok)),
            )
            .child(Notice::warning("FTP sends your password without encryption."))
            .child(ProgressBar::new(0.6))
    }
}

struct Code(Entity<EditorState>, FocusHandle);

impl Render for Code {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        CodeEditor::new(&self.0, "server.ts")
    }
}

struct Empty(FocusHandle);

impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        EmptyState::new(Icon::Transfers, "No transfers").text("Files you upload or download show up here.")
    }
}

macro_rules! panel {
    ($name:ident, $title:literal, $icon:expr, $focus:tt) => {
        impl EventEmitter<PanelEvent> for $name {}

        impl Focusable for $name {
            fn focus_handle(&self, _: &App) -> FocusHandle {
                self.$focus.clone()
            }
        }

        impl Panel for $name {
            fn panel_name(&self) -> &'static str {
                $title
            }
        }

        impl PanelFace for $name {
            fn title(&self, _: &App) -> SharedString {
                $title.into()
            }

            fn mark(&self, _: &App) -> Option<Icon> {
                Some($icon)
            }
        }
    };
}

panel!(Controls, "Controls", Icon::Settings, focus);
panel!(Code, "server.ts", Icon::Code, 1);
panel!(Empty, "Transfers", Icon::Transfers, 0);

struct Gallery {
    stage: Entity<DockStage>,
}

impl Gallery {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let controls = cx.new(|cx| Controls {
            host: text_state("", "sftp.example.com", window, cx),
            password: password_state("Password", window, cx),
            protocol: 0,
            is_on: true,
            focus: cx.focus_handle(),
        });
        let code = cx.new(|cx| {
            let editor = editor_state(language_of("server.ts"), SAMPLE, window, cx);
            Code(editor, cx.focus_handle())
        });
        let empty = cx.new(|cx| Empty(cx.focus_handle()));
        let area = dock::dock_area("gallery", None, TabMenus::new(), window, cx);
        area.update(cx, |area, cx| {
            let right = DockLayout::v_split()
                .child(DockLayout::tabs().panel(code), None)
                .child(DockLayout::tabs().panel(empty), None);
            let layout = DockLayout::h_split()
                .child(DockLayout::tabs().panel(controls), None)
                .child(right, None);
            area.set_center(layout, window, cx);
        });
        Self {
            stage: cx.new(|cx| DockStage::new(area, cx)),
        }
    }
}

impl Render for Gallery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        frame::root(cx)
            .child(div().flex_1().min_h_0().child(self.stage.clone()))
            .child(toast::layer(cx))
    }
}

fn main() {
    gpui_kit::application().with_assets(IconAssets).run(|cx| {
        gpui_kit::init(cx);
        quay_ui::init(cx);
        dock::register_face::<Controls>(cx);
        dock::register_face::<Code>(cx);
        dock::register_face::<Empty>(cx);
        let bounds = Bounds::centered(None, size(px(1200.), px(760.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..WindowOptions::default()
        };
        gpui_kit::open_window(options, cx, |window, cx| cx.new(|cx| Gallery::new(window, cx))).detach();
    });
}
