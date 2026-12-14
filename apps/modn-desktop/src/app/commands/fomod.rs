//! Webview commands for the FOMOD option wizard. The webview gets the
//! installer schema and sends back the chosen options; Rust validates their
//! shape, writes the selections file and runs the reviewed install.

use super::args::{selected, with_path};
use super::{ensure_not_cancelled, run_blocking, run_write};
use crate::app::error::{CommandError, plan_blocked};
use crate::app::state::{AppState, RunGuard};
use crate::backend::{Game, PlanDocument};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::ffi::OsString;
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
    let args = show(Path::new(&archive));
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
    let preview = install(&game, &archive, file.path(), None);
    let plan = run_blocking(&state.busy, move || {
        PlanDocument::decode(backend.call(&preview)?)
    })
    .await?;
    ensure_not_cancelled(&run)?;
    if !plan.reviewable() {
        return Err(plan_blocked().into());
    }
    let commit = install(&game, &archive, file.path(), Some(&plan.review_identity));
    run_write(app, state, run, commit).await
}

pub(super) fn show(archive: &Path) -> Vec<OsString> {
    vec![
        "fomod".into(),
        "show".into(),
        archive.as_os_str().to_os_string(),
        "--if-present".into(),
    ]
}

/// `install --dry-run` without `review`, `install --yes --review` with it.
fn install(game: &Game, archive: &Path, file: &Path, review: Option<&str>) -> Vec<OsString> {
    let mut args = selected(game);
    args.push("install".into());
    args.push(archive.as_os_str().to_os_string());
    let mut fomod = OsString::from("--fomod=");
    fomod.push(file.as_os_str());
    args.push(fomod);
    match review {
        None => args.push("--dry-run".into()),
        Some(identity) => {
            args.push("--yes".into());
            args.push("--review".into());
            args.push(identity.into());
        }
    }
    with_path(args, &game.path)
}

/// `install <link> --dry-run --download --fomod=FILE` without `review`,
/// `install <link> --yes --review --fomod=FILE` with it.
pub(super) fn direct_install(
    game: &Game,
    link: &str,
    file: &Path,
    review: Option<&str>,
) -> Vec<OsString> {
    let mut args = selected(game);
    args.push("install".into());
    args.push(link.into());
    if review.is_none() {
        args.push("--dry-run".into());
        args.push("--download".into());
    }
    let mut fomod = OsString::from("--fomod=");
    fomod.push(file.as_os_str());
    args.push(fomod);
    if let Some(identity) = review {
        args.push("--yes".into());
        args.push("--review".into());
        args.push(identity.into());
    }
    with_path(args, &game.path)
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
