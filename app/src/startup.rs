use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui_kit::{App, AppContext, AsyncApp, Task, TitlebarOptions, WindowOptions, point, px};
use quay_core::Profile;
use quay_storage::{Settings, Storage, WindowPlacement};
use quay_ui::icon::IconAssets;

use crate::file_picker::SystemFilePicker;
use crate::screens::shell::Shell;
use crate::screens::workspace::register_panels;
use crate::services::Services;
use crate::state::AppState;
use crate::window_placement::{MIN_SIZE, Opening};
use crate::{APP_ID, commands, overlay, window_frame};

const APP_NAME: &str = "Quay";

struct Saved {
    storage: Storage,
    settings: Settings,
    profiles: Vec<Profile>,
    window: Option<WindowPlacement>,
}

pub fn open_app() -> ExitCode {
    let failed = Arc::new(AtomicBool::new(false));
    let has_failed = Arc::clone(&failed);
    gpui_kit::application().with_assets(IconAssets).run(move |cx| {
        gpui_kit::init(cx);
        quay_ui::init(cx);
        overlay::init(cx);
        register_panels(cx);
        cx.set_app_identity(APP_ID, APP_NAME);
        cx.spawn(async move |cx| {
            if let Err(error) = start(cx).await {
                tracing::error!("Quay could not start: {error:#}");
                has_failed.store(true, Ordering::Relaxed);
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
    match failed.load(Ordering::Relaxed) {
        true => ExitCode::FAILURE,
        false => ExitCode::SUCCESS,
    }
}

fn read_saved() -> anyhow::Result<Saved> {
    let storage = Storage::open()?;
    Ok(Saved {
        settings: storage.settings(),
        profiles: storage.profiles(),
        window: storage.window(),
        storage,
    })
}

async fn start(cx: &mut AsyncApp) -> anyhow::Result<()> {
    let saved = cx.background_spawn(async { read_saved() }).await?;
    let (state, opening) = cx.update(|cx| {
        let services = Services::new(saved.storage, Rc::new(SystemFilePicker), cx.background_executor())?;
        let state = AppState::new(services, saved.settings, saved.profiles, cx);
        commands::register(cx);
        let opening = open_window(state.clone(), saved.window, cx);
        anyhow::Ok((state, opening))
    })?;
    opening.await?;
    let settings = state.settings.clone();
    state
        .updates
        .update(cx, |updates, cx| updates.check_regularly(settings, cx));
    Ok(())
}

fn open_window(state: AppState, saved: Option<WindowPlacement>, cx: &mut App) -> Task<anyhow::Result<()>> {
    let uses_system_frame = state.settings.read(cx).current().system_window_frame;
    let opening = Opening::new(saved, cx);
    let options = WindowOptions {
        window_bounds: Some(opening.bounds),
        display_id: opening.display,
        app_id: Some(APP_ID.to_owned()),
        titlebar: Some(TitlebarOptions {
            title: Some(APP_NAME.into()),
            appears_transparent: !uses_system_frame,
            traffic_light_position: (!uses_system_frame).then(|| point(px(14.), px(15.))),
        }),
        window_decorations: Some(window_frame::wanted_decorations(uses_system_frame)),
        window_min_size: Some(MIN_SIZE),
        app_owns_titlebar_drag: !uses_system_frame,
        ..WindowOptions::default()
    };
    let opening = gpui_kit::open_window(options, cx, |window, cx| cx.new(|cx| Shell::new(state, window, cx)));
    cx.spawn(async move |_| opening.await.map(|_| ()))
}
