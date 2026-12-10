//! Stack commands: list the collections, read the suggested collection,
//! decline it, install the chosen mods of it as one stack, or import a pack
//! lockfile as one stack.

use super::args;
use super::{Approvals, run_blocking, run_write};
use crate::app::error::CommandError;
use crate::app::state::{AppState, RunGuard};
use crate::backend::Game;
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;

/// The collection that Modn suggests for this installation, or `null`.
pub(crate) async fn collection_suggestion(
    state: &AppState,
    game: Game,
) -> Result<Value, CommandError> {
    let args = args::collection_suggest(&game)?;
    let backend = state.backend()?;
    let busy = Arc::clone(&state.busy);
    run_blocking(&busy, move || backend.call(&args)).await
}

/// The collections of every bucket for the game.
pub(crate) async fn list_collections(
    state: &AppState,
    game_id: String,
) -> Result<Value, CommandError> {
    let args = args::collection_list(&game_id)?;
    let backend = state.backend()?;
    let busy = Arc::clone(&state.busy);
    run_blocking(&busy, move || backend.call(&args)).await
}

/// The `featured` collection of `main` for the game, which orders the
/// Featured view.
pub(crate) async fn featured_collection(
    state: &AppState,
    game_id: String,
) -> Result<Value, CommandError> {
    let args = args::featured_collection(&game_id)?;
    let backend = state.backend()?;
    let busy = Arc::clone(&state.busy);
    run_blocking(&busy, move || backend.call(&args)).await
}

/// Remember that the user declined the suggested collection.
pub(crate) async fn decline_collection(
    state: &AppState,
    game_id: String,
    bucket: String,
    collection: String,
) -> Result<Value, CommandError> {
    let args = args::collection_decline(&game_id, &bucket, &collection)?;
    let backend = state.backend()?;
    let busy = Arc::clone(&state.busy);
    run_blocking(&busy, move || backend.call(&args)).await
}

/// One collection install: the target collection and the mods to skip.
pub(crate) struct CollectionInstall {
    pub(crate) bucket: String,
    pub(crate) collection: String,
    pub(crate) skip: Vec<String>,
}

/// Install the chosen mods of a collection in one transaction.
pub(crate) async fn install_collection(
    app: &tauri::AppHandle,
    state: &AppState,
    run: RunGuard,
    game: Game,
    target: CollectionInstall,
    approvals: Approvals,
) -> Result<Value, CommandError> {
    let commit = args::collection_install(
        &game,
        &target.bucket,
        &target.collection,
        &target.skip,
        approvals.allow_native_injector,
        &approvals.allow_executables,
    )?;
    run_write(app, state, run, commit).await
}

/// Install the packages of a pack lockfile in one transaction.
pub(crate) async fn import_pack(
    app: &tauri::AppHandle,
    state: &AppState,
    run: RunGuard,
    game: Game,
    pack: String,
    approvals: Approvals,
) -> Result<Value, CommandError> {
    let commit = args::pack_import(
        &game,
        Path::new(&pack),
        approvals.allow_native_injector,
        &approvals.allow_executables,
    )?;
    run_write(app, state, run, commit).await
}
