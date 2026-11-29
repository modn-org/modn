mod blocking;
mod commands;
mod error;
mod media;
mod nxm_links;
mod state;
mod theme_assets;
mod theme_diagnostics;
mod theme_protocol;
mod window;

use crate::backend::{Backend, has_default_theme_flag};
use state::AppState;
use tauri::{Emitter, Manager, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

pub(crate) fn run() {
    let default_theme = has_default_theme_flag(&std::env::args_os().collect::<Vec<_>>());
    let (backend, startup_error) = match Backend::from_args() {
        Ok(backend) => (Some(backend), None),
        Err(error) => (None, Some(format!("{error:#}"))),
    };
    let state = AppState::new(backend, default_theme);
    let launch: Vec<String> = std::env::args().skip(1).collect();
    if let Some(link) = nxm_links::link_in(&launch) {
        state.nxm.receive(link);
    }
    let result = media::register(theme_protocol::register(
        tauri::Builder::default().plugin(tauri_plugin_single_instance::init(forward_launch)),
    ))
    .plugin(tauri_plugin_dialog::init())
    .manage(state)
    .invoke_handler(tauri::generate_handler![
        commands::games::list_games,
        commands::games::list_installations,
        commands::library::list_packages,
        commands::library::catalog,
        commands::library::pick_archive,
        commands::library::pick_pack,
        commands::collections::import_pack,
        commands::operations::install_archive,
        commands::operations::uninstall,
        commands::operations::install_mod,
        commands::library::plan_install,
        commands::library::load_media,
        commands::collections::collection_suggestion,
        commands::collections::featured_collection,
        commands::collections::decline_collection,
        commands::collections::install_collection,
        commands::packages::set_pin,
        commands::packages::recover,
        commands::operations::update,
        commands::history::history,
        commands::history::undo,
        commands::games::detect_games,
        commands::games::activate_game,
        commands::games::add_game,
        commands::games::remove_game,
        commands::games::play,
        commands::library::diagnostics,
        commands::library::copy_diagnostics,
        commands::library::open_log_folder,
        commands::operations::cancel_run,
        commands::themes::list_themes,
        commands::themes::resolve_theme,
        commands::themes::select_theme,
        commands::themes::reset_theme,
        commands::themes::import_theme,
        commands::nxm::take_nxm_links,
        commands::nxm::resolve_nxm,
        commands::nxm::dismiss_nxm,
    ])
    .setup(move |app| {
        window::create(app)?;
        if let Some(message) = startup_error.as_deref() {
            app.dialog()
                .message(format!("Cannot start Modn Desktop: {message}"))
                .title("Modn")
                .kind(MessageDialogKind::Error)
                .blocking_show();
            app.handle().exit(1);
            return Ok(());
        }
        guard_close(app);
        Ok(())
    })
    .run(tauri::generate_context!());
    if let Err(error) = result {
        eprintln!("Modn Desktop failed: {error}");
        std::process::exit(1);
    }
}

/// A second launch, such as a clicked `nxm://` link, hands its arguments to
/// this instance and exits. The link stays in Rust; the webview gets an event.
fn forward_launch(app: &tauri::AppHandle, args: Vec<String>, _cwd: String) {
    if let Some(link) = nxm_links::link_in(&args)
        && app.state::<AppState>().nxm.receive(link).is_some()
        && let Err(error) = app.emit(NXM_EVENT, ())
    {
        eprintln!("Modn could not deliver an nxm link event: {error}");
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

const NXM_EVENT: &str = "modn://nxm";

fn guard_close(app: &mut tauri::App) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let handle = window.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event
            && handle.state::<AppState>().busy.is_busy()
        {
            api.prevent_close();
            handle
                .dialog()
                .message("Modn is still working. Wait for the operation to finish.")
                .title("Modn")
                .kind(MessageDialogKind::Warning)
                .show(|_| {});
        }
    });
}
