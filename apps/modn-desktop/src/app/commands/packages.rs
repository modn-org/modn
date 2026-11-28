//! Package maintenance commands: pin or unpin a managed package, and
//! recover interrupted transactions.

use super::args;
use super::{installation, run_blocking};
use crate::app::error::CommandError;
use crate::app::state::AppState;
use serde_json::Value;
use std::sync::Arc;

/// Pin or unpin one managed package. A pin changes manager state only.
#[tauri::command]
pub(crate) async fn set_pin(
    state: tauri::State<'_, AppState>,
    game_id: String,
    path: String,
    package_id: String,
    pinned: bool,
) -> Result<Value, CommandError> {
    let args = args::pin(&installation(game_id, path), &package_id, pinned)?;
    let backend = state.backend()?;
    let busy = Arc::clone(&state.busy);
    run_blocking(&busy, move || backend.call(&args)).await
}

/// Recover the interrupted transactions through `modn recover --yes`.
#[tauri::command]
pub(crate) async fn recover(
    state: tauri::State<'_, AppState>,
    game_id: String,
) -> Result<Value, CommandError> {
    let args = args::recover(&game_id)?;
    let backend = state.backend()?;
    let busy = Arc::clone(&state.busy);
    run_blocking(&busy, move || backend.call(&args)).await
}
