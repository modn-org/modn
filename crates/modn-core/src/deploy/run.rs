//! Bounded execution of one deploy tool with snapshot and rollback.
//!
//! The run holds the transaction lock, snapshots the declared outputs, records
//! the pending journal, then runs the tool under the shared bounded runner. A
//! failure, timeout or cancellation restores the exact pre-run bytes; the only
//! exception is an unconfirmed process tree, which keeps the evidence for
//! `modn recover`.

use super::commit;
use super::manifest::DeployFileChange;
use super::plan::{plan_deploy, DeployPlan};
use super::snapshot;
use crate::error::{code_of, coded, with_code, ErrorCode};
use crate::manager_roots::ManagerRoots;
use crate::process::{self, RunError};
use crate::progress::OperationControl;
use crate::state::generated::{insert_pending_deploy, PendingDeployRecord};
use crate::state::Store;
use crate::transactions::lock_store;
use anyhow::Result;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// How the deploy tool exited.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct DeployExit {
    /// Operating-system exit code, or `None` when a signal ended the process.
    pub code: Option<i32>,
    /// Whether a kept output stream lost bytes before its tail.
    pub truncated: bool,
}

/// One committed deploy and its exact diff.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct DeployResult {
    /// Registered game ID.
    pub game_id: String,
    /// Canonical installation root.
    pub installation: PathBuf,
    /// Snapshot directory name, also the history operation ID.
    pub operation_id: String,
    /// Regular files the snapshot recorded before the run.
    pub snapshot_files: usize,
    /// Bytes the snapshot recorded before the run.
    pub snapshot_bytes: u64,
    /// How the tool exited.
    pub exit: DeployExit,
    /// Wall-clock duration of the tool run.
    pub duration_ms: u64,
    /// Paths the commit created, replaced or deleted.
    pub changed: Vec<DeployFileChange>,
    /// Kept standard error tail of the tool.
    pub stderr: String,
}

/// Plan, snapshot, run and commit one deploy.
///
/// The operation control's token stops the child and its process tree. A
/// cancelled, timed-out or failed tool restores every declared output, clears
/// the pending journal and removes the snapshot before the error returns. The
/// caller owns the lock only through this call.
///
/// # Errors
///
/// Returns the planning codes, [`ErrorCode::DeployFailed`],
/// [`ErrorCode::Cancelled`], [`ErrorCode::DeployOutputUnsafe`] or
/// [`ErrorCode::DeployProcessTreeNotStopped`].
pub fn run_deploy(
    roots: &ManagerRoots,
    store: &Store,
    game_id: &str,
    installation: &Path,
    timeout_override: Option<u64>,
    control: &OperationControl,
) -> Result<DeployResult> {
    let _lock = lock_store(store)?;
    let plan = plan_deploy(roots, Some(store), game_id, installation, timeout_override)?;
    let generated_before = store.generated_files(&plan.installation)?;
    let snapshot_dir = snapshot::take(
        &store.state_root,
        "",
        &plan.game_id,
        &plan.installation,
        &plan.outputs,
        generated_before,
    )?;
    let operation_id = snapshot::adopt_directory_id(&snapshot_dir)?;
    let manifest = snapshot::load_manifest(&snapshot_dir)?;
    if let Err(error) = record_pending(store, &plan, &operation_id) {
        let _ = fs::remove_dir_all(&snapshot_dir);
        return Err(error);
    }

    let mut command = Command::new(&plan.tool_path);
    command.args(&plan.args).current_dir(&plan.installation);
    let started = Instant::now();
    let outcome = process::run(
        &mut command,
        control.token(),
        Duration::from_secs(plan.timeout_seconds),
    );
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

    let output = match outcome {
        Ok(output) => output,
        Err(RunError::Tree(error)) => {
            return Err(coded(
                ErrorCode::DeployProcessTreeNotStopped,
                format!(
                    "DEPLOY_PROCESS_TREE_NOT_STOPPED: cannot confirm the deploy process tree \
                     stopped: {error}; the snapshot and pending journal are kept for 'modn recover'"
                ),
            ));
        }
        Err(RunError::Cancelled(streams)) => {
            return Err(fail(
                store,
                &plan,
                &operation_id,
                &snapshot_dir,
                ErrorCode::Cancelled,
                "deploy was cancelled".to_owned(),
                Some((&streams.stderr, streams.stderr_truncated)),
            ));
        }
        Err(RunError::Timeout(streams)) => {
            return Err(fail(
                store,
                &plan,
                &operation_id,
                &snapshot_dir,
                ErrorCode::DeployFailed,
                format!("deploy timed out after {} seconds", plan.timeout_seconds),
                Some((&streams.stderr, streams.stderr_truncated)),
            ));
        }
        Err(RunError::Spawn(error)) => {
            return Err(fail(
                store,
                &plan,
                &operation_id,
                &snapshot_dir,
                ErrorCode::DeployFailed,
                format!("cannot start the deploy tool: {error}"),
                None,
            ));
        }
        Err(RunError::Io { error, streams }) => {
            return Err(fail(
                store,
                &plan,
                &operation_id,
                &snapshot_dir,
                ErrorCode::DeployFailed,
                format!("cannot wait for the deploy tool: {error}"),
                Some((&streams.stderr, streams.stderr_truncated)),
            ));
        }
    };
    if !output.status.success() {
        let ended = output.status.code().map_or_else(
            || "was terminated by a signal".to_owned(),
            |code| format!("exited with code {code}"),
        );
        return Err(fail(
            store,
            &plan,
            &operation_id,
            &snapshot_dir,
            ErrorCode::DeployFailed,
            format!("deploy tool {} {ended}", plan.tool),
            Some((&output.stderr, output.stderr_truncated)),
        ));
    }

    let prepared = match commit::prepare(store, &plan, &manifest) {
        Ok(prepared) => prepared,
        Err(error) if code_of(&error) == Some(ErrorCode::DeployOutputUnsafe) => {
            return Err(refuse_outputs(
                store,
                &plan,
                &operation_id,
                &snapshot_dir,
                error,
            ));
        }
        Err(error) => return Err(with_code(error, ErrorCode::DeployFailed)),
    };
    let changed = match commit::commit(store, &plan, &operation_id, &snapshot_dir, prepared) {
        Ok(changed) => changed,
        Err(error) => return Err(with_code(error, ErrorCode::DeployFailed)),
    };
    Ok(DeployResult {
        game_id: plan.game_id,
        installation: plan.installation,
        operation_id,
        snapshot_files: manifest.files.len(),
        snapshot_bytes: manifest.files.iter().map(|file| file.bytes).sum(),
        exit: DeployExit {
            code: output.status.code(),
            truncated: output.stdout_truncated || output.stderr_truncated,
        },
        duration_ms,
        changed,
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

/// Run one deploy without progress reporting or cancellation.
///
/// # Errors
///
/// Returns the same codes as [`run_deploy`].
pub fn run_deploy_default(
    roots: &ManagerRoots,
    store: &Store,
    game_id: &str,
    installation: &Path,
    timeout_override: Option<u64>,
) -> Result<DeployResult> {
    run_deploy(
        roots,
        store,
        game_id,
        installation,
        timeout_override,
        &OperationControl::default(),
    )
}

fn record_pending(store: &Store, plan: &DeployPlan, operation_id: &str) -> Result<()> {
    let pending = PendingDeployRecord {
        transaction_id: operation_id.to_owned(),
        snapshot: operation_id.to_owned(),
        tool: plan.tool.clone(),
        args: plan.args.clone(),
        outputs: plan.outputs.clone(),
    };
    let tx = store.connection.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO pending_transactions
             (id, action, status, game_path, package_id, archive_blake3)
         VALUES (?1, 'deploy', 'pending', ?2, 'deploy', NULL)",
        rusqlite::params![operation_id, plan.installation.to_string_lossy().as_ref()],
    )?;
    insert_pending_deploy(&tx, &pending)?;
    tx.commit()?;
    Ok(())
}

/// Restore the outputs, clear the journal and remove the snapshot.
///
/// A restore failure keeps the snapshot and journal for `modn recover` and
/// reports [`ErrorCode::DeployFailed`].
fn fail(
    store: &Store,
    plan: &DeployPlan,
    operation_id: &str,
    snapshot_dir: &Path,
    code: ErrorCode,
    detail: String,
    tail: Option<(&[u8], bool)>,
) -> anyhow::Error {
    let note = tail.map_or_else(String::new, |(stderr, truncated)| {
        stderr_note(stderr, truncated)
    });
    match snapshot::restore_full(snapshot_dir, &plan.installation) {
        Ok(summary) => {
            let cleanup = discard(store, operation_id).and_then(|()| remove_snapshot(snapshot_dir));
            let mut message = format!(
                "{}: {detail}{note}; restored {} file(s) from the snapshot",
                code.as_str(),
                summary.files_restored
            );
            if let Err(error) = cleanup {
                message.push_str(&format!("; cleanup failed: {error:#}"));
            }
            coded(code, message)
        }
        Err(error) => coded(
            ErrorCode::DeployFailed,
            format!(
                "DEPLOY_FAILED: {detail}{note}; cannot restore the deploy snapshot: {error:#}; \
                 the snapshot and pending journal are kept for 'modn recover'"
            ),
        ),
    }
}

/// Restore after a post-run output was refused, keeping `DeployOutputUnsafe`.
fn refuse_outputs(
    store: &Store,
    plan: &DeployPlan,
    operation_id: &str,
    snapshot_dir: &Path,
    error: anyhow::Error,
) -> anyhow::Error {
    match snapshot::restore_full(snapshot_dir, &plan.installation) {
        Ok(summary) => {
            let cleanup = discard(store, operation_id).and_then(|()| remove_snapshot(snapshot_dir));
            let mut message = format!(
                "{error:#}; restored {} file(s) from the snapshot",
                summary.files_restored
            );
            if let Err(error) = cleanup {
                message.push_str(&format!("; cleanup failed: {error:#}"));
            }
            coded(ErrorCode::DeployOutputUnsafe, message)
        }
        Err(restore_error) => coded(
            ErrorCode::DeployFailed,
            format!(
                "{error:#}; cannot restore the deploy snapshot: {restore_error:#}; the snapshot \
                 and pending journal are kept for 'modn recover'"
            ),
        ),
    }
}

fn stderr_note(stderr: &[u8], truncated: bool) -> String {
    let text = String::from_utf8_lossy(stderr);
    let text = text.trim();
    if text.is_empty() {
        return String::new();
    }
    if truncated {
        format!(
            "; stderr (truncated to the last {} bytes): {text}",
            process::OUTPUT_TAIL_LIMIT
        )
    } else {
        format!("; stderr: {text}")
    }
}

fn discard(store: &Store, operation_id: &str) -> Result<()> {
    let tx = store.connection.unchecked_transaction()?;
    crate::state::generated::delete_pending_deploy(&tx, operation_id)?;
    tx.execute(
        "DELETE FROM pending_transactions WHERE id=?1",
        [operation_id],
    )?;
    tx.commit()?;
    Ok(())
}

fn remove_snapshot(snapshot_dir: &Path) -> Result<()> {
    match fs::remove_dir_all(snapshot_dir) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}
