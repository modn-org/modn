use super::args::profile as args;
use super::run_blocking;
use crate::app::error::CommandError;
use crate::app::state::AppState;
use crate::backend::Game;
use serde_json::Value;
use std::sync::Arc;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

pub(crate) async fn set_enabled(
    state: &AppState,
    game: Game,
    package_id: &str,
    enabled: bool,
) -> Result<Value, CommandError> {
    let args = args::set_enabled(&game, package_id, enabled)?;
    let backend = state.backend()?;
    let busy = Arc::clone(&state.busy);
    run_blocking(&busy, move || backend.call_with_inactivity_timeout(&args)).await
}

pub(crate) async fn delete_profile(
    app: &tauri::AppHandle,
    state: &AppState,
    game: Game,
    name: String,
) -> Result<Option<Value>, CommandError> {
    let args = args::delete_profile(&game, &name)?;
    if !confirm_delete(app, name).await? {
        return Ok(None);
    }
    super::call_cli(state, args).await.map(Some)
}

async fn confirm_delete(app: &tauri::AppHandle, name: String) -> Result<bool, CommandError> {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .message(format!(
                "Delete the profile {name}? Modn also forgets each mod that no other profile has. The files in the game do not change."
            ))
            .title("Modn")
            .kind(MessageDialogKind::Warning)
            .buttons(MessageDialogButtons::YesNo)
            .blocking_show()
    })
    .await
    .map_err(|_| CommandError::backend_failed())
}
