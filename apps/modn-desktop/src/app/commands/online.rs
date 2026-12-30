use super::args::online as args;
use super::library::download_images;
use crate::app::error::CommandError;
use crate::app::state::AppState;
use serde_json::Value;
use std::ffi::OsString;

pub(crate) async fn ask(state: &AppState, args: Vec<OsString>) -> Result<Value, CommandError> {
    let backend = state.backend()?;
    tauri::async_runtime::spawn_blocking(move || backend.call_with_inactivity_timeout(&args))
        .await
        .map_err(|_| CommandError::backend_failed())?
        .map_err(CommandError::from)
}

pub(crate) async fn load_images(
    state: &AppState,
    game_id: &str,
    urls: &[String],
    batch_id: &str,
) -> Result<Value, CommandError> {
    let args = args::images(game_id, urls)?;
    if !state.auto_images() {
        return Ok(Value::Array(Vec::new()));
    }
    let answer = download_images(state, args, batch_id).await?;
    state.media.accept_online(&answer)
}
