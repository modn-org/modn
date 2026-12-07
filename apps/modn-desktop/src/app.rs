mod appearance;
mod blocking;
mod commands;
mod error;
mod media;
mod nxm_handler;
mod nxm_links;
mod state;
mod theme_assets;
mod theme_diagnostics;
mod theme_protocol;
mod window;

use crate::backend::{Backend, has_default_theme_flag, has_silent_flag};
use state::AppState;
use tauri::{Emitter, Manager, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

pub(crate) fn run() {
    let launch_args: Vec<_> = std::env::args_os().collect();
    let nxm_action = nxm_handler::action_in(&launch_args);
    if let Some(action) = nxm_action
        && has_silent_flag(&launch_args)
    {
        run_silent_nxm_handler(action);
        return;
    }
    let context = tauri::generate_context!();
    if let Some(action) = nxm_action {
        change_nxm_handler(action, context);
        return;
    }
    let default_theme = has_default_theme_flag(&launch_args);
    let (backend, startup_error) = match Backend::from_args() {
        Ok(backend) => (Some(backend), None),
        Err(error) => (None, Some(format!("{error:#}"))),
    };
    let appearance =
        appearance::Appearance::load(backend.as_ref().map(|backend| backend.state.as_path()));
    let state = AppState::new(backend, default_theme, appearance);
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
        commands::collections::list_collections,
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
        commands::appearance::set_appearance,
        commands::nxm::take_nxm_links,
        commands::nxm::resolve_nxm,
        commands::nxm::dismiss_nxm,
        commands::fomod::fomod_installer,
        commands::fomod::install_fomod,
        commands::adoption::adopt_catalog,
        commands::nxm::nxm_handler_status,
        commands::nxm::set_nxm_handler,
    ])
    .setup(move |app| {
        let appearance = app.state::<AppState>().appearance();
        window::create(app, appearance)?;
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
    .run(context);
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

fn run_silent_nxm_handler(action: nxm_handler::Action) {
    let result = nxm_handler_command(action)
        .and_then(|command| nxm_handler::Handler::current_user().apply(action, &command));
    if let Err(error) = result {
        eprintln!("Modn could not change the nxm:// handler: {error:#}");
        std::process::exit(1);
    }
}

/// Run a `--register-nxm-handler` or `--unregister-nxm-handler` launch: change
/// the handler, report the result in a dialog and exit without a window.
fn change_nxm_handler(action: nxm_handler::Action, context: tauri::Context) {
    let result = nxm_handler_command(action)
        .and_then(|command| nxm_handler::Handler::current_user().apply(action, &command));
    let (message, kind, code) = match result {
        Ok(outcome) => (outcome.message().to_owned(), MessageDialogKind::Info, 0),
        Err(error) => (
            format!("Modn could not change the nxm:// handler: {error:#}"),
            MessageDialogKind::Error,
            1,
        ),
    };
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            app.dialog()
                .message(message)
                .title("Modn")
                .kind(kind)
                .blocking_show();
            app.handle().exit(code);
            Ok(())
        })
        .run(context);
    if let Err(error) = result {
        eprintln!("Modn Desktop failed: {error}");
        std::process::exit(1);
    }
}

fn nxm_handler_command(action: nxm_handler::Action) -> anyhow::Result<String> {
    if action == nxm_handler::Action::Unregister {
        return Ok(String::new());
    }
    let backend = Backend::from_args()?;
    nxm_handler::command_line(&std::env::current_exe()?, &backend)
}

fn guard_close(app: &mut tauri::App) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let handle = window.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event
            && handle.state::<AppState>().has_active_work()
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
