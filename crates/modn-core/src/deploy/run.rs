use super::manifest::DeployFileChange;
use super::operation::{BeginDeploy, DeployOperation};
use super::plan::plan_deploy;
use super::prepare;
use crate::error::{code_of, coded, with_code, ErrorCode};
use crate::manager_roots::ManagerRoots;
use crate::process::{self, RunError};
use crate::progress::OperationControl;
use crate::state::Store;
use crate::transactions::journal::JournalAction;
use crate::transactions::lock_store;
use anyhow::Result;
use serde::Serialize;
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
    store: &mut Store,
    game_id: &str,
    installation: &Path,
    timeout_override: Option<u64>,
    control: &OperationControl,
) -> Result<DeployResult> {
    let _lock = lock_store(store)?;
    let plan = plan_deploy(roots, Some(store), game_id, installation, timeout_override)?;
    let mut operation = DeployOperation::begin(
        store,
        &BeginDeploy {
            action: JournalAction::Deploy,
            game_id: &plan.game_id,
            installation: &plan.installation,
            tool: &plan.tool,
            args: &plan.args,
            outputs: &plan.outputs,
        },
    )?;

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
                operation,
                ErrorCode::Cancelled,
                "deploy was cancelled".to_owned(),
                Some((&streams.stderr, streams.stderr_truncated)),
            ));
        }
        Err(RunError::Timeout(streams)) => {
            return Err(fail(
                operation,
                ErrorCode::DeployFailed,
                format!("deploy timed out after {} seconds", plan.timeout_seconds),
                Some((&streams.stderr, streams.stderr_truncated)),
            ));
        }
        Err(RunError::Spawn(error)) => {
            return Err(fail(
                operation,
                ErrorCode::DeployFailed,
                format!("cannot start the deploy tool: {error}"),
                None,
            ));
        }
        Err(RunError::Io { error, streams }) => {
            return Err(fail(
                operation,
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
            operation,
            ErrorCode::DeployFailed,
            format!("deploy tool {} {ended}", plan.tool),
            Some((&output.stderr, output.stderr_truncated)),
        ));
    }

    let prepared = match prepare::prepare(&operation, &plan) {
        Ok(prepared) => prepared,
        Err(error) if code_of(&error) == Some(ErrorCode::DeployOutputUnsafe) => {
            let refusal = format!("{error:#}");
            return Err(roll_back(
                operation,
                ErrorCode::DeployOutputUnsafe,
                &refusal,
                &refusal,
            ));
        }
        Err(error) => return Err(with_code(error, ErrorCode::DeployFailed)),
    };
    operation
        .commit(&prepared.changed, &prepared.generated, None)
        .map_err(|error| with_code(error, ErrorCode::DeployFailed))?;
    let manifest = operation.into_manifest();
    Ok(DeployResult {
        game_id: plan.game_id,
        installation: plan.installation,
        snapshot_files: manifest.files.len(),
        snapshot_bytes: manifest.files.iter().map(|file| file.bytes).sum(),
        operation_id: manifest.id,
        exit: DeployExit {
            code: output.status.code(),
            truncated: output.stdout_truncated || output.stderr_truncated,
        },
        duration_ms,
        changed: prepared.changed,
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
    store: &mut Store,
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

fn fail(
    operation: DeployOperation<'_>,
    code: ErrorCode,
    detail: String,
    tail: Option<(&[u8], bool)>,
) -> anyhow::Error {
    let note = tail.map_or_else(String::new, |(stderr, truncated)| {
        stderr_note(stderr, truncated)
    });
    roll_back(
        operation,
        code,
        &format!("{}: {detail}{note}", code.as_str()),
        &format!("DEPLOY_FAILED: {detail}{note}"),
    )
}

fn roll_back(
    operation: DeployOperation<'_>,
    code: ErrorCode,
    restored: &str,
    unrestored: &str,
) -> anyhow::Error {
    match operation.roll_back() {
        Ok(rollback) => {
            let mut message = format!(
                "{restored}; restored {} file(s) from the snapshot",
                rollback.files_restored
            );
            if let Err(error) = rollback.cleanup {
                message.push_str(&format!("; cleanup failed: {error:#}"));
            }
            coded(code, message)
        }
        Err(error) => coded(
            ErrorCode::DeployFailed,
            format!(
                "{unrestored}; cannot restore the deploy snapshot: {error:#}; \
                 the snapshot and pending journal are kept for 'modn recover'"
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
