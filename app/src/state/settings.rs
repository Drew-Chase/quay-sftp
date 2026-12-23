use gpui_kit::{App, Context};
use quay_storage::Settings;
use quay_ui::{
    theme::Theme,
    toast::{self, Toast},
};

use crate::services::Services;

pub struct AppSettings {
    services: Services,
    current: Settings,
}

impl AppSettings {
    pub fn new(services: Services, current: Settings, cx: &mut App) -> Self {
        let settings = Self { services, current };
        settings.apply_theme(cx);
        settings
    }

    pub fn current(&self) -> &Settings {
        &self.current
    }

    pub fn change(&mut self, change: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        let mut changed = self.current.clone();
        change(&mut changed);
        if changed == self.current {
            return;
        }
        self.current = changed.clone();
        self.apply_theme(cx);
        let saving = self
            .services
            .with_storage(move |storage| storage.save_settings(&changed));
        cx.spawn(async move |_, cx| {
            if let Some(Err(error)) = saving.wait().await {
                let message = format!("The settings could not be saved: {error}");
                cx.update(|cx| toast::show(Toast::error(message), cx));
            }
        })
        .detach();
        cx.notify();
    }

    fn apply_theme(&self, cx: &mut App) {
        let theme = Theme {
            code_size: f32::from(self.current.code_font_size),
            reduce_motion: self.current.reduce_motion,
        };
        theme.install(cx);
    }
}
