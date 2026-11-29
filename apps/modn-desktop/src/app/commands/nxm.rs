//! Webview commands for clicked `nxm://` links (#247). Each takes an opaque
//! handle; the link and its key stay in Rust.

use super::run_blocking;
use crate::app::error::CommandError;
use crate::app::state::AppState;
use serde_json::Value;
use std::ffi::OsString;

/// The handles of links that arrived since the webview last asked.
#[tauri::command]
pub(crate) async fn take_nxm_links(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<String>, CommandError> {
    Ok(state.nxm.take_unseen())
}

/// The catalog releases that the link behind `handle` downloads. The
/// result names the Nexus mod and file, never the key or the expiry.
#[tauri::command]
pub(crate) async fn resolve_nxm(
    state: tauri::State<'_, AppState>,
    handle: String,
) -> Result<Value, CommandError> {
    let link = state
        .nxm
        .link(&handle)
        .ok_or_else(CommandError::nxm_expired)?;
    let backend = state.backend()?;
    let args: Vec<OsString> = vec!["nxm".into(), "resolve".into(), link.into()];
    let mut value = run_blocking(&state.busy, move || backend.call(&args)).await?;
    if let Value::Object(object) = &mut value {
        object.insert("handle".to_owned(), Value::String(handle));
    }
    Ok(value)
}

/// Forget the link behind `handle`.
#[tauri::command]
pub(crate) async fn dismiss_nxm(
    state: tauri::State<'_, AppState>,
    handle: String,
) -> Result<(), CommandError> {
    state.nxm.remove(&handle);
    Ok(())
}

/// The `--nxm` arguments for an install that uses the link behind `handle`.
pub(super) fn install_args(
    state: &AppState,
    handle: Option<&str>,
) -> Result<Vec<OsString>, CommandError> {
    let Some(handle) = handle else {
        return Ok(Vec::new());
    };
    let link = state
        .nxm
        .link(handle)
        .ok_or_else(CommandError::nxm_expired)?;
    Ok(vec!["--nxm".into(), link.into()])
}
