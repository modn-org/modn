//! Webview commands for the FOMOD option wizard. The webview gets the
//! installer schema and sends back the chosen options; Rust validates their
//! shape, writes the selections file and runs the reviewed install.

use super::args;
use super::{ensure_not_cancelled, run_blocking, run_write};
use crate::app::error::CommandError;
use crate::app::state::{AppState, RunGuard};
use crate::backend::{Game, PlanDocument};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The chosen options, by step, then group: the `--fomod=FILE` document.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Selections {
    steps: BTreeMap<String, BTreeMap<String, Vec<String>>>,
}

/// The installer schema of `archive`, or `null` when it has no installer.
pub(crate) async fn fomod_installer(
    state: &AppState,
    archive: String,
) -> Result<Value, CommandError> {
    let backend = state.backend()?;
    let args = args::fomod_show(Path::new(&archive));
    run_blocking(&state.busy, move || backend.call(&args)).await
}

/// Install `archive` through its FOMOD installer with `selections`.
pub(crate) async fn install_fomod(
    app: &tauri::AppHandle,
    state: &AppState,
    run: RunGuard,
    game: Game,
    archive: String,
    selections: Selections,
) -> Result<Value, CommandError> {
    let backend = state.backend()?;
    let archive = PathBuf::from(archive);
    let file = SelectionsFile::write(&selections)?;
    let preview = args::fomod_archive_dry_run(&game, &archive, file.path(), false, &[])?;
    let plan = run_blocking(&state.busy, move || {
        PlanDocument::decode(backend.call(&preview)?)
    })
    .await?;
    ensure_not_cancelled(&run)?;
    if !plan.reviewable() {
        return Err(CommandError::plan_blocked());
    }
    let commit = args::fomod_archive_commit(
        &game,
        &archive,
        file.path(),
        false,
        &[],
        &plan.review_identity,
    )?;
    run_write(app, state, run, commit).await
}

/// A selections file in the temporary directory that the drop removes.
pub(super) struct SelectionsFile {
    path: PathBuf,
}

static NEXT_FILE: AtomicU64 = AtomicU64::new(0);

impl SelectionsFile {
    pub(super) fn write(selections: &Selections) -> Result<Self, CommandError> {
        let path = std::env::temp_dir().join(format!(
            "modn-fomod-{}-{}.json",
            std::process::id(),
            NEXT_FILE.fetch_add(1, Ordering::SeqCst)
        ));
        let bytes = serde_json::to_vec(selections)
            .map_err(|error| CommandError::from(anyhow::Error::from(error)))?;
        fs::write(&path, bytes).map_err(|error| CommandError::from(anyhow::Error::from(error)))?;
        Ok(Self { path })
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for SelectionsFile {
    fn drop(&mut self) {
        fs::remove_file(&self.path).ok();
    }
}

#[cfg(test)]
#[path = "fomod_tests.rs"]
mod tests;
