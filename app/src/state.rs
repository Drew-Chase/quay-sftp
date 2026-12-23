mod profiles;
mod settings;
mod updates;

use gpui_kit::{App, AppContext, Entity};
use quay_core::Profile;
use quay_storage::{Settings, WindowPlacement};

use crate::services::Services;

pub use profiles::Profiles;
pub use settings::AppSettings;
pub use updates::{UpdateStep, Updates, UpdatesEvent};

/// Everything that outlives a connection. Clones share the same state.
#[derive(Clone)]
pub struct AppState {
    pub services: Services,
    pub settings: Entity<AppSettings>,
    pub profiles: Entity<Profiles>,
    pub updates: Entity<Updates>,
}

impl AppState {
    pub fn new(services: Services, settings: Settings, profiles: Vec<Profile>, cx: &mut App) -> Self {
        Self {
            settings: cx.new(|cx| AppSettings::new(services.clone(), settings, cx)),
            profiles: cx.new(|_| Profiles::new(services.clone(), profiles)),
            updates: cx.new(Updates::new),
            services,
        }
    }

    pub fn save_window(&self, placement: WindowPlacement, _: &App) -> impl Future<Output = ()> + use<> {
        let saving = self
            .services
            .with_storage(move |storage| storage.save_window(&placement));
        async move {
            if let Some(Err(error)) = saving.wait().await {
                tracing::warn!("the window's place was not saved: {error}");
            }
        }
    }
}
