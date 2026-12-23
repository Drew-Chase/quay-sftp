mod component_theme;
mod tokens;

use gpui_kit::{
    App, Global,
    base::{ReduceMotionPreference, set_reduce_motion_preference},
};

pub use tokens::{Colors, Tokens, oklch};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub code_size: f32,
    pub reduce_motion: bool,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            code_size: Tokens::embedded().code_size,
            reduce_motion: false,
        }
    }
}

impl Global for Theme {}

impl Theme {
    pub fn global(cx: &App) -> Self {
        *cx.global::<Self>()
    }

    pub fn install(self, cx: &mut App) {
        cx.set_global(self);
        let motion = match self.reduce_motion {
            true => ReduceMotionPreference::Reduce,
            false => ReduceMotionPreference::System,
        };
        set_reduce_motion_preference(motion, cx);
        component_theme::apply(&self, cx);
        cx.refresh_windows();
    }
}

pub trait ThemeContext {
    fn colors(&self) -> &'static Colors;
}

impl ThemeContext for App {
    fn colors(&self) -> &'static Colors {
        &Tokens::embedded().colors
    }
}

pub(crate) fn init(cx: &mut App) {
    Theme::default().install(cx);
}
