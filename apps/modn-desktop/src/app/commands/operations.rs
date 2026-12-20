use super::args;
use super::fomod::{Selections, SelectionsFile};
use super::{Approvals, ensure_not_cancelled, run_blocking, run_write};
use crate::app::error::CommandError;
use crate::app::state::{AppState, Busy, RunGuard};
use crate::backend::{Backend, Game, PlanDocument, Review};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(crate) async fn install_archive(
    app: &tauri::AppHandle,
    state: &AppState,
    run: RunGuard,
    game: Game,
    archive: String,
    approvals: Approvals,
) -> Result<Value, CommandError> {
    let backend = state.backend()?;
    let source = PathBuf::from(archive);
    let review = run_review(&state.busy, &backend, &game, &source).await?;
    ensure_not_cancelled(&run)?;

    let plan = archive_plan(&state.busy, &backend, &game, &review, &approvals).await?;
    ensure_not_cancelled(&run)?;
    if !plan.reviewable() {
        if let Some(candidates) = executable_approval(&plan, &approvals.allow_executables) {
            let mut vetted = approvals.allow_executables.clone();
            vetted.extend(candidates.iter().cloned());
            let plan = archive_dry_run(
                &state.busy,
                &backend,
                &game,
                &review.archive,
                approvals.allow_native_injector,
                &vetted,
            )
            .await?;
            ensure_not_cancelled(&run)?;
            if plan.reviewable() {
                return Err(CommandError::approval_required(false, candidates));
            }
        }
        return Err(CommandError::plan_blocked());
    }

    let commit = args::install_archive_commit(
        &game,
        &review.archive,
        approvals.allow_native_injector,
        &approvals.allow_executables,
        &plan.review_identity,
    )?;

    let fresh = run_review(&state.busy, &backend, &game, &source).await?;
    ensure_not_cancelled(&run)?;
    ensure_review_unchanged(&review.plan, &fresh.plan)?;
    if !plan.same_review(&review.plan) {
        let fresh_plan = archive_dry_run(
            &state.busy,
            &backend,
            &game,
            &review.archive,
            approvals.allow_native_injector,
            &approvals.allow_executables,
        )
        .await?;
        ensure_not_cancelled(&run)?;
        ensure_plan_unchanged(&plan, &fresh_plan)?;
    }
    ensure_not_cancelled(&run)?;
    run_write(app, state, run, commit).await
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
    approvals: &Approvals,
) -> Result<PlanDocument, CommandError> {
    if approvals.allow_native_injector || !approvals.allow_executables.is_empty() {
        return archive_dry_run(
            busy,
            backend,
            game,
            &review.archive,
            approvals.allow_native_injector,
            &approvals.allow_executables,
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
        let path = blocker.executable.as_deref()?;
        if !args::game_relative(path) || approved.iter().any(|approved| approved == path) {
            return None;
        }
        candidates.insert(path.to_string());
    }
    if candidates.is_empty() {
        return None;
    }
    Some(candidates.into_iter().collect())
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

pub(crate) async fn install_mod(
    app: &tauri::AppHandle,
    state: &AppState,
    run: RunGuard,
    game: Game,
    mod_id: String,
    approvals: Approvals,
    nxm: Option<String>,
) -> Result<Value, CommandError> {
    let mut commit = args::install_mod_commit(
        &game,
        &mod_id,
        approvals.allow_native_injector,
        &approvals.allow_executables,
    )?;
    commit.extend(super::nxm::install_args(state, nxm.as_deref())?);
    let result = run_write(app, state, run, commit).await;
    if result.is_ok()
        && let Some(handle) = nxm
    {
        state.nxm.remove(&handle);
    }
    result
}

async fn direct_dry_run(
    busy: &Arc<Busy>,
    backend: &Backend,
    game: &Game,
    link: &str,
    allow_native_injector: bool,
    executables: &[String],
) -> Result<PlanDocument, CommandError> {
    let load = args::nxm_direct_dry_run(game, link, allow_native_injector, executables)?;
    let backend = backend.clone();
    run_blocking(busy, move || PlanDocument::decode(backend.call(&load)?)).await
}

pub(crate) async fn install_nxm_direct(
    app: &tauri::AppHandle,
    state: &AppState,
    run: RunGuard,
    game: Game,
    handle: String,
    approvals: Approvals,
    selections: Option<Selections>,
) -> Result<Value, CommandError> {
    let link = state
        .nxm
        .link(&handle)
        .ok_or_else(CommandError::nxm_expired)?;
    let backend = state.backend()?;
    let result = if let Some(selections) = selections {
        let file = SelectionsFile::write(&selections)?;
        let preview = args::fomod_nxm_direct_dry_run(&game, &link, file.path(), false, &[])?;
        let plan = run_blocking(&state.busy, move || {
            PlanDocument::decode(backend.call(&preview)?)
        })
        .await?;
        ensure_not_cancelled(&run)?;
        if !plan.reviewable() {
            return Err(CommandError::plan_blocked());
        }
        let commit = args::fomod_nxm_direct_commit(
            &game,
            &link,
            file.path(),
            false,
            &[],
            &plan.review_identity,
        )?;
        run_write(app, state, run, commit).await
    } else {
        let displayed = state.nxm.reviewed_identity(&handle);
        let base = direct_dry_run(&state.busy, &backend, &game, &link, false, &[]).await?;
        ensure_not_cancelled(&run)?;
        if displayed.as_deref() != Some(base.review_identity.as_str()) {
            return Err(CommandError::plan_changed());
        }
        let plan = if approvals.allow_native_injector || !approvals.allow_executables.is_empty() {
            direct_dry_run(
                &state.busy,
                &backend,
                &game,
                &link,
                approvals.allow_native_injector,
                &approvals.allow_executables,
            )
            .await?
        } else {
            base
        };
        ensure_not_cancelled(&run)?;
        if !plan.reviewable() {
            if let Some(candidates) = executable_approval(&plan, &approvals.allow_executables) {
                let mut vetted = approvals.allow_executables.clone();
                vetted.extend(candidates.iter().cloned());
                let plan = direct_dry_run(
                    &state.busy,
                    &backend,
                    &game,
                    &link,
                    approvals.allow_native_injector,
                    &vetted,
                )
                .await?;
                ensure_not_cancelled(&run)?;
                if plan.reviewable() {
                    return Err(CommandError::approval_required(false, candidates));
                }
            }
            return Err(CommandError::plan_blocked());
        }
        let commit = args::nxm_direct_commit(
            &game,
            &link,
            approvals.allow_native_injector,
            &approvals.allow_executables,
            &plan.review_identity,
        )?;
        let fresh = direct_dry_run(
            &state.busy,
            &backend,
            &game,
            &link,
            approvals.allow_native_injector,
            &approvals.allow_executables,
        )
        .await?;
        ensure_not_cancelled(&run)?;
        ensure_plan_unchanged(&plan, &fresh)?;
        run_write(app, state, run, commit).await
    };
    if result.is_ok() {
        state.nxm.remove(&handle);
    }
    result
}

pub(crate) async fn update(
    app: &tauri::AppHandle,
    state: &AppState,
    run: RunGuard,
    game: Game,
    package_id: String,
    approvals: Approvals,
) -> Result<Value, CommandError> {
    let backend = state.backend()?;
    let list = args::list_packages(&game);
    let packages = run_blocking(&state.busy, move || backend.call(&list)).await?;
    ensure_not_cancelled(&run)?;
    let commit = args::update(
        &game,
        &packages,
        &package_id,
        approvals.allow_native_injector,
        &approvals.allow_executables,
    )?;
    ensure_not_cancelled(&run)?;
    run_write(app, state, run, commit).await
}

#[cfg(test)]
#[path = "operations_tests.rs"]
mod tests;
