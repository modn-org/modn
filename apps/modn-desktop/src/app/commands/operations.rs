use super::args;
use super::fomod::{Selections, SelectionsFile};
use super::reviewed_install::{self, Target};
use super::{Approvals, ensure_not_cancelled, run_blocking, run_write};
use crate::app::error::CommandError;
use crate::app::state::{AppState, RunGuard};
use crate::backend::Game;
use serde_json::Value;
use std::path::PathBuf;

pub(crate) async fn install_archive(
    app: &tauri::AppHandle,
    state: &AppState,
    run: RunGuard,
    game: Game,
    archive: String,
    approvals: Approvals,
) -> Result<Value, CommandError> {
    reviewed_install::execute(
        app.clone(),
        state,
        run,
        game,
        Target::Archive {
            source: PathBuf::from(archive),
        },
        approvals,
    )
    .await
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
    let target = match selections {
        Some(selections) => Target::NxmFomod {
            handle,
            link,
            selections: SelectionsFile::write(&selections)?,
        },
        None => {
            let displayed = state.nxm.reviewed_identity(&handle);
            Target::NxmDirect {
                handle,
                link,
                displayed,
            }
        }
    };
    reviewed_install::execute(app.clone(), state, run, game, target, approvals).await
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
