//! Stack commands: list the collections, read the suggested collection,
//! decline it, install the chosen mods of it as one stack, or import a pack
//! lockfile as one stack.

use super::args;
use super::{installation, run_blocking, run_write};
use crate::app::error::CommandError;
use crate::app::state::AppState;
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;

/// The collection that Modn suggests for this installation, or `null`.
#[tauri::command]
pub(crate) async fn collection_suggestion(
    state: tauri::State<'_, AppState>,
    game_id: String,
    path: String,
) -> Result<Value, CommandError> {
    let args = args::collection_suggest(&installation(game_id, path))?;
    let backend = state.backend()?;
    let busy = Arc::clone(&state.busy);
    run_blocking(&busy, move || backend.call(&args)).await
}

/// The collections of every bucket for the game.
#[tauri::command]
pub(crate) async fn list_collections(
    state: tauri::State<'_, AppState>,
    game_id: String,
) -> Result<Value, CommandError> {
    let args = args::collection_list(&game_id)?;
    let backend = state.backend()?;
    let busy = Arc::clone(&state.busy);
    run_blocking(&busy, move || backend.call(&args)).await
}

/// The `featured` collection of `main` for the game, which orders the
/// Featured view.
#[tauri::command]
pub(crate) async fn featured_collection(
    state: tauri::State<'_, AppState>,
    game_id: String,
) -> Result<Value, CommandError> {
    let args = args::featured_collection(&game_id)?;
    let backend = state.backend()?;
    let busy = Arc::clone(&state.busy);
    run_blocking(&busy, move || backend.call(&args)).await
}

/// Remember that the user declined the suggested collection.
#[tauri::command]
pub(crate) async fn decline_collection(
    state: tauri::State<'_, AppState>,
    game_id: String,
    bucket: String,
    collection: String,
) -> Result<Value, CommandError> {
    let args = args::collection_decline(&game_id, &bucket, &collection)?;
    let backend = state.backend()?;
    let busy = Arc::clone(&state.busy);
    run_blocking(&busy, move || backend.call(&args)).await
}

/// Install the chosen mods of a collection in one transaction.
#[tauri::command]
#[expect(
    clippy::too_many_arguments,
    reason = "The webview contract names every approval and run field explicitly"
)]
pub(crate) async fn install_collection(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    game_id: String,
    path: String,
    bucket: String,
    collection: String,
    skip: Vec<String>,
    allow_native_injector: bool,
    allow_executables: Vec<String>,
    run_id: String,
) -> Result<Value, CommandError> {
    let run = state.runs.start(&run_id)?;
    let game = installation(game_id, path);
    let commit = args::collection_install(
        &game,
        &bucket,
        &collection,
        &skip,
        allow_native_injector,
        &allow_executables,
    )?;
    run_write(&app, &state, run, commit).await
}

/// Install the packages of a pack lockfile in one transaction.
#[tauri::command]
#[expect(
    clippy::too_many_arguments,
    reason = "The webview contract names every approval and run field explicitly"
)]
pub(crate) async fn import_pack(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    game_id: String,
    path: String,
    pack: String,
    allow_native_injector: bool,
    allow_executables: Vec<String>,
    run_id: String,
) -> Result<Value, CommandError> {
    let run = state.runs.start(&run_id)?;
    let game = installation(game_id, path);
    let commit = args::pack_import(
        &game,
        Path::new(&pack),
        allow_native_injector,
        &allow_executables,
    )?;
    run_write(&app, &state, run, commit).await
}
