use super::{Approvals, args, run_write};
use crate::app::error::CommandError;
use crate::app::state::{AppState, RunGuard};
use serde_json::Value;
use std::sync::Arc;

pub(crate) async fn history(state: &AppState, game_id: String) -> Result<Value, CommandError> {
    let backend = state.backend()?;
    let busy = Arc::clone(&state.busy);
    let args = args::history(&game_id);
    super::run_blocking(&busy, move || backend.call(&args)).await
}

pub(crate) async fn undo(
    app: &tauri::AppHandle,
    state: &AppState,
    run: RunGuard,
    operation_id: String,
    approvals: Approvals,
) -> Result<Value, CommandError> {
    let commit = args::undo(
        &operation_id,
        approvals.allow_native_injector,
        &approvals.allow_executables,
    )?;
    run_write(app, state, run, commit).await
}
