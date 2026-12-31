mod appearance;
mod auto_images;
mod blocking;
mod commands;
mod error;
mod media;
mod nxm_handler;
mod nxm_links;
mod platform;
mod setting_file;
mod state;
mod theme_assets;
mod theme_diagnostics;
mod theme_protocol;
mod transfer;
mod update_settings;
mod updater;
mod window;
mod work_gate;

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
    let profile = backend.as_ref().map(|backend| backend.state.as_path());
    let appearance = appearance::Appearance::load(profile);
    let auto_images = auto_images::AutoImages::load(profile);
    let update_settings = update_settings::UpdateSettings::load(profile);
    let state = AppState::new(backend, default_theme, appearance, auto_images)
        .with_update_settings(update_settings);
    let launch: Vec<&str> = launch_args.iter().filter_map(|arg| arg.to_str()).collect();
    if let Some(link) = nxm_links::link_in(&launch) {
        state.nxm.receive(link);
    }
    let result = media::register(theme_protocol::register(
        tauri::Builder::default().plugin(tauri_plugin_single_instance::init(forward_launch)),
    ))
    .plugin(tauri_plugin_dialog::init())
    .plugin(tauri_plugin_updater::Builder::new().build())
    .manage(state)
    .manage(updater::KeptUpdate::default())
    .invoke_handler(tauri::generate_handler![
        commands::dispatch::cli_query,
        commands::dispatch::cli_write,
        commands::dispatch::theme,
        commands::dispatch::nxm,
        commands::host::host,
    ])
    .setup(move |app| {
        let appearance = app.state::<AppState>().appearance();
        window::create(app, appearance)?;
        if let Some(message) = startup_error.as_deref() {
            let message = format!("Cannot start Modn Desktop: {message}");
            show_and_exit(app, message, MessageDialogKind::Error, 1);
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

fn show_and_exit(app: &tauri::App, message: String, kind: MessageDialogKind, code: i32) {
    let dialog = app.dialog().message(message).title("Modn").kind(kind);
    let handle = app.handle().clone();
    // GTK shows a dialog only while its main loop runs, and setup blocks it.
    if cfg!(target_os = "linux") {
        dialog.show(move |_| handle.exit(code));
    } else {
        dialog.blocking_show();
        handle.exit(code);
    }
}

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
            show_and_exit(app, message, kind, code);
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
