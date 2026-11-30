use super::args;
use super::{ensure_not_cancelled, installation, run_blocking, run_write};
use crate::app::error::{CommandError, plan_blocked};
use crate::app::state::{AppState, Busy};
use crate::backend::{Backend, Game, PlanDocument, Review};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[tauri::command]
#[expect(
    clippy::too_many_arguments,
    reason = "The webview contract names every approval and run field explicitly"
)]
pub(crate) async fn install_archive(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    game_id: String,
    path: String,
    archive: String,
    allow_native_injector: bool,
    allow_executables: Vec<String>,
    run_id: String,
) -> Result<Value, CommandError> {
    let run = state.runs.start(&run_id)?;
    let backend = state.backend()?;
    let game = installation(game_id, path);
    let source = PathBuf::from(archive);
    let review = run_review(&state.busy, &backend, &game, &source).await?;
    ensure_not_cancelled(&run)?;

    let plan = archive_plan(
        &state.busy,
        &backend,
        &game,
        &review,
        allow_native_injector,
        &allow_executables,
    )
    .await?;
    ensure_not_cancelled(&run)?;
    if !plan.reviewable() {
        if let Some(candidates) = executable_approval(&plan, &allow_executables) {
            let mut vetted = allow_executables.clone();
            vetted.extend(candidates.iter().cloned());
            let plan = archive_dry_run(
                &state.busy,
                &backend,
                &game,
                &review.archive,
                allow_native_injector,
                &vetted,
            )
            .await?;
            ensure_not_cancelled(&run)?;
            if plan.reviewable() {
                return Err(CommandError::approval_required(false, candidates));
            }
        }
        return Err(plan_blocked().into());
    }

    let mut commit = args::install_archive_commit(
        &game,
        &review.archive,
        allow_native_injector,
        &allow_executables,
    )?;
    commit.extend(["--review".into(), plan.review_identity.clone().into()]);

    let fresh = run_review(&state.busy, &backend, &game, &source).await?;
    ensure_not_cancelled(&run)?;
    ensure_review_unchanged(&review.plan, &fresh.plan)?;
    if !plan.same_review(&review.plan) {
        let fresh_plan = archive_dry_run(
            &state.busy,
            &backend,
            &game,
            &review.archive,
            allow_native_injector,
            &allow_executables,
        )
        .await?;
        ensure_not_cancelled(&run)?;
        ensure_plan_unchanged(&plan, &fresh_plan)?;
    }
    ensure_not_cancelled(&run)?;
    run_write(&app, &state, run, commit).await
}

async fn run_review(
    busy: &Arc<Busy>,
    backend: &Backend,
    game: &Game,
    archive: &Path,
) -> Result<Review, CommandError> {
    let backend = backend.clone();
    let game = game.clone();
    let archive = archive.to_path_buf();
    run_blocking(busy, move || backend.review(&game, &archive)).await
}

async fn archive_dry_run(
    busy: &Arc<Busy>,
    backend: &Backend,
    game: &Game,
    archive: &Path,
    allow_native_injector: bool,
    executables: &[String],
) -> Result<PlanDocument, CommandError> {
    let args = args::install_archive_dry_run(game, archive, allow_native_injector, executables)?;
    let backend = backend.clone();
    run_blocking(busy, move || PlanDocument::decode(backend.call(&args)?)).await
}

async fn archive_plan(
    busy: &Arc<Busy>,
    backend: &Backend,
    game: &Game,
    review: &Review,
    allow_native_injector: bool,
    executables: &[String],
) -> Result<PlanDocument, CommandError> {
    if allow_native_injector || !executables.is_empty() {
        return archive_dry_run(
            busy,
            backend,
            game,
            &review.archive,
            allow_native_injector,
            executables,
        )
        .await;
    }
    Ok(review.plan.clone())
}

fn executable_approval(plan: &PlanDocument, approved: &[String]) -> Option<Vec<String>> {
    let mut candidates = BTreeSet::new();
    for blocker in &plan.blockers {
        match blocker.code.as_str() {
            "EXECUTABLE_PAYLOAD" => {}
            "NO_INSTALLABLE_FILES" => continue,
            _ => return None,
        }
        let path = executable_path(&blocker.message)?;
        if approved.iter().any(|approved| approved == path) {
            return None;
        }
        candidates.insert(path.to_string());
    }
    if candidates.is_empty() {
        return None;
    }
    Some(candidates.into_iter().collect())
}

fn executable_path(message: &str) -> Option<&str> {
    let path = message
        .strip_prefix("Executable payload: ")
        .or_else(|| message.strip_prefix("Executable target: "))?;
    let tool = path.ends_with(".exe") && path.split('/').any(|part| part == "tools");
    (tool && args::game_relative(path)).then_some(path)
}

fn ensure_review_unchanged(
    reviewed: &PlanDocument,
    fresh: &PlanDocument,
) -> Result<(), CommandError> {
    if reviewed.archive_blake3.is_empty() || reviewed.archive_blake3 != fresh.archive_blake3 {
        return Err(CommandError::digest_mismatch());
    }
    ensure_plan_unchanged(reviewed, fresh)
}

fn ensure_plan_unchanged(plan: &PlanDocument, fresh: &PlanDocument) -> Result<(), CommandError> {
    if !plan.same_review(fresh) {
        return Err(CommandError::plan_changed());
    }
    Ok(())
}

#[tauri::command]
#[expect(
    clippy::too_many_arguments,
    reason = "The webview contract names every approval and run field explicitly"
)]
pub(crate) async fn install_mod(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    game_id: String,
    path: String,
    mod_id: String,
    allow_native_injector: bool,
    allow_executables: Vec<String>,
    nxm: Option<String>,
    run_id: String,
) -> Result<Value, CommandError> {
    let run = state.runs.start(&run_id)?;
    let game = installation(game_id, path);
    let mut commit =
        args::install_mod_commit(&game, &mod_id, allow_native_injector, &allow_executables)?;
    commit.extend(super::nxm::install_args(&state, nxm.as_deref())?);
    let result = run_write(&app, &state, run, commit).await;
    if result.is_ok()
        && let Some(handle) = nxm
    {
        state.nxm.remove(&handle);
    }
    result
}

#[tauri::command]
pub(crate) async fn uninstall(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    game_id: String,
    path: String,
    package_id: String,
    run_id: String,
) -> Result<Value, CommandError> {
    let run = state.runs.start(&run_id)?;
    let commit = args::uninstall(&installation(game_id, path), &package_id);
    run_write(&app, &state, run, commit).await
}

#[tauri::command]
#[expect(
    clippy::too_many_arguments,
    reason = "The webview contract names every approval and run field explicitly"
)]
pub(crate) async fn update(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    game_id: String,
    path: String,
    package_id: String,
    allow_native_injector: bool,
    allow_executables: Vec<String>,
    run_id: String,
) -> Result<Value, CommandError> {
    let run = state.runs.start(&run_id)?;
    let backend = state.backend()?;
    let game = installation(game_id, path);
    let list = args::list_packages(&game);
    let packages = run_blocking(&state.busy, move || backend.call(&list)).await?;
    ensure_not_cancelled(&run)?;
    let commit = args::update(
        &game,
        &packages,
        &package_id,
        allow_native_injector,
        &allow_executables,
    )?;
    ensure_not_cancelled(&run)?;
    run_write(&app, &state, run, commit).await
}

#[tauri::command]
pub(crate) fn cancel_run(
    state: tauri::State<'_, AppState>,
    run_id: String,
) -> Result<(), CommandError> {
    state.runs.cancel(&run_id);
    Ok(())
}

#[cfg(test)]
#[path = "operations_tests.rs"]
mod tests;
