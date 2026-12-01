use crate::app::appearance::AppearanceMode;
use crate::app::error::CommandError;
use crate::app::state::AppState;
use serde_json::{Value, json};
use tauri::Manager;

#[tauri::command]
pub(crate) async fn set_appearance(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    mode: String,
) -> Result<Value, CommandError> {
    let Some(mode) = AppearanceMode::parse(&mode) else {
        return Err(CommandError::new("INVALID_ARGUMENTS"));
    };
    state.set_appearance(mode)?;
    if let Some(window) = app.get_webview_window("main") {
        window
            .set_theme(mode.theme())
            .map_err(|_| CommandError::new("IO_ERROR"))?;
        window
            .set_background_color(Some(mode.surface()))
            .map_err(|_| CommandError::new("IO_ERROR"))?;
    }
    Ok(json!({"appearance": mode.as_str()}))
}
