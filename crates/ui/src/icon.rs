use std::borrow::Cow;

use gpui_kit::{
    App, AssetSource, Hsla, IntoElement, RenderOnce, Result, SharedString, Styled, Window,
    assets::{Assets, IconName, icon_assets},
    px, svg,
};

macro_rules! icons {
    ($($name:ident => $drawing:ident,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Icon {
            $($name,)*
        }

        impl Icon {
            pub const ALL: &[Self] = &[$(Self::$name,)*];

            pub fn path(self) -> SharedString {
                match self {
                    $(Self::$name => IconName::$drawing.path(),)*
                }
            }
        }

        icon_assets!(Drawings, [$($drawing,)*]);
    };
}

icons! {
    Alert => TriangleAlert,
    Back => ArrowLeft,
    Bookmark => Bookmark,
    Check => Check,
    ChevronDown => ChevronDown,
    ChevronLeft => ChevronLeft,
    ChevronRight => ChevronRight,
    Close => X,
    CloseWindow => WindowClose,
    Code => Code,
    Copy => Copy,
    Device => HardDrive,
    Down => ArrowDown,
    Download => Download,
    Edit => Pencil,
    Error => CircleAlert,
    External => ExternalLink,
    File => File,
    FilePlus => FilePlus,
    Filter => Funnel,
    Folder => Folder,
    FolderOpen => FolderOpen,
    FolderPlus => FolderPlus,
    Forget => Unlink,
    Globe => Globe,
    Grid => LayoutGrid,
    Image => Image,
    Info => Info,
    Key => KeyRound,
    Link => Link,
    List => List,
    Lock => Lock,
    LogOut => LogOut,
    Maximize => WindowMaximize,
    Minimize => WindowMinimize,
    Minus => Minus,
    More => Ellipsis,
    Panels => LayoutDashboard,
    Pause => Pause,
    Play => Play,
    Plug => Plug,
    Plus => Plus,
    Preview => Eye,
    Refresh => RefreshCw,
    Restore => WindowRestore,
    Save => Save,
    Search => Search,
    Server => Server,
    Settings => Settings,
    Shield => ShieldCheck,
    Sort => ListFilter,
    SplitDown => PanelBottom,
    SplitRight => PanelRight,
    Star => Star,
    Terminal => SquareTerminal,
    Transfers => ArrowRightLeft,
    Trash => Trash,
    Tree => FolderTree,
    Unlocked => LockOpen,
    Up => ArrowUp,
    Upload => Upload,
    User => User,
    Zoom => Maximize2,
}

/// Our icons and the ones the controls of `gpui-kit` use. Give it to `Application::with_assets`.
pub struct IconAssets;

impl AssetSource for IconAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match Drawings.load(path)? {
            Some(drawing) => Ok(Some(drawing)),
            None => Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = Drawings.list(path)?;
        paths.extend(Assets.list(path)?);
        Ok(paths)
    }
}

pub fn icon(icon: Icon) -> IconView {
    IconView {
        icon,
        color: None,
        size: 14.,
    }
}

#[derive(IntoElement)]
pub struct IconView {
    icon: Icon,
    color: Option<Hsla>,
    size: f32,
}

impl IconView {
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }

    pub fn size(mut self, pixels: f32) -> Self {
        self.size = pixels;
        self
    }
}

impl RenderOnce for IconView {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        svg()
            .path(self.icon.path())
            .flex_none()
            .size(px(self.size))
            .text_color(self.color.unwrap_or_else(|| window.text_style().color))
    }
}

#[cfg(test)]
#[path = "../tests/icon.rs"]
mod tests;
