pub(crate) mod adoption;
pub(crate) mod appearance;
pub(crate) mod dispatch;
pub(crate) mod domain;
pub(crate) mod fomod;
pub(crate) mod games;
pub(crate) mod host;
pub(crate) mod library;
pub(crate) mod nxm;
pub(crate) mod online;
pub(crate) mod operations;
pub(crate) mod profiles;
pub(crate) mod settings;
pub(crate) mod themes;

mod args;
mod link;
mod reviewed_install;
#[cfg(test)]
mod tests;

use crate::app::error::CommandError;
use crate::app::state::{AppState, RunGuard};
use crate::backend::{CancelToken, ProgressEvent};
use serde_json::Value;
use std::ffi::OsString;
use tauri::Emitter;

pub(super) use crate::app::blocking::run_blocking;
pub(crate) use domain::Approvals;

#[cfg(test)]
pub(crate) const COMMANDS: &[&str] = &["cli_query", "cli_write", "theme", "nxm", "host"];

const PROGRESS_EVENT: &str = "modn://progress";

pub(crate) fn ensure_not_cancelled(run: &RunGuard) -> Result<(), CommandError> {
    if run.token().is_cancelled() {
        return Err(CommandError::cancelled());
    }
    Ok(())
}

pub(super) async fn call_cli(state: &AppState, args: Vec<OsString>) -> Result<Value, CommandError> {
    let backend = state.backend()?;
    run_blocking(&state.busy, move || backend.call(&args)).await
}

pub(super) async fn write_cli(
    app: &tauri::AppHandle,
    state: &AppState,
    run: RunGuard,
    args: Vec<OsString>,
) -> Result<Value, CommandError> {
    run_write(app, state, run, args).await
}

pub(super) async fn run_write(
    app: &tauri::AppHandle,
    state: &AppState,
    run: RunGuard,
    args: Vec<OsString>,
) -> Result<Value, CommandError> {
    run_step(app, state, &run, args).await
}

pub(super) async fn run_step(
    app: &tauri::AppHandle,
    state: &AppState,
    run: &RunGuard,
    args: Vec<OsString>,
) -> Result<Value, CommandError> {
    ensure_not_cancelled(run)?;
    let backend = state.backend()?;
    let cancel: CancelToken = run.token();
    let app = app.clone();
    let event_run_id = run.run_id().to_string();
    let _guard = state.busy.begin();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let mut on_event = |event: ProgressEvent| {
            emit_progress(&app, &event_run_id, &event);
        };
        backend.call_with_progress(&args, &cancel, &mut on_event)
    })
    .await;
    match result {
        Ok(Ok(value)) => Ok(with_operation_id(value)),
        Ok(Err(error)) => Err(CommandError::from(error)),
        Err(_) => Err(CommandError::backend_failed()),
    }
}

fn with_operation_id(value: Value) -> Value {
    let mut object = match value {
        Value::Object(object) => object,
        other => return other,
    };
    let operation_id = object
        .get("operation_id")
        .and_then(Value::as_str)
        .map(str::to_owned);
    if let Some(operation_id) = operation_id {
        object.insert("operationId".to_owned(), Value::String(operation_id));
    }
    Value::Object(object)
}

pub(crate) fn emit_progress(app: &tauri::AppHandle, run_id: &str, event: &ProgressEvent) {
    if let Err(error) = app.emit(PROGRESS_EVENT, progress_payload(run_id, event)) {
        eprintln!("Modn could not deliver a progress event: {error}");
    }
}

fn progress_payload(run_id: &str, event: &ProgressEvent) -> Value {
    serde_json::json!({"runId": run_id, "event": event})
}
