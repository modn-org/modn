//! Webview commands for clicked `nxm://` links (#247). Each takes an opaque
//! handle; the link and its key stay in Rust.

use super::run_blocking;
use crate::app::error::CommandError;
use crate::app::nxm_handler::{Action, Handler, command_line};
use crate::app::state::AppState;
use serde_json::Value;
use std::ffi::OsString;

/// The handles of links that arrived since the webview last asked.
pub(crate) fn take_nxm_links(state: &AppState) -> Vec<String> {
    state.nxm.take_unseen()
}

/// The catalog releases that the link behind `handle` downloads. The
/// result names the Nexus mod and file, never the key or the expiry.
pub(crate) async fn resolve_nxm(state: &AppState, handle: String) -> Result<Value, CommandError> {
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
pub(crate) fn dismiss_nxm(state: &AppState, handle: String) {
    state.nxm.remove(&handle);
}

/// Who opens `nxm://` links: `modn`, `other_program` or `unset`.
pub(crate) fn nxm_handler_status() -> Result<Value, CommandError> {
    Ok(serde_json::json!({"handler": Handler::current_user().status()}))
}

/// Make Modn the per-user `nxm://` handler, or give the scheme back to the
/// previous handler.
pub(crate) fn set_nxm_handler(state: &AppState, register: bool) -> Result<Value, CommandError> {
    let (action, command) = if register {
        let exe = std::env::current_exe().map_err(anyhow::Error::from)?;
        (Action::Register, command_line(&exe, &state.backend()?)?)
    } else {
        (Action::Unregister, String::new())
    };
    let handler = Handler::current_user();
    let outcome = handler.apply(action, &command)?;
    Ok(serde_json::json!({"message": outcome.message(), "handler": handler.status()}))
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
