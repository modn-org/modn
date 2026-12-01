//! Read-only deploy plan for one installed game.
//!
//! Planning resolves the selected game module, validates the installation, the
//! timeout and the declared tool, and measures the declared outputs. It never
//! writes a game file or manager state.

use super::walk::{is_link_or_reparse, walk_output_files};
use crate::discovery;
use crate::error::{coded, ErrorCode};
use crate::game_modules::{self, ModuleSelection};
use crate::manager_roots::ManagerRoots;
use crate::state::Store;
use anyhow::{Context, Result};
use serde::Serialize;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

/// One declared deploy output and what it currently holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct DeployOutputSummary {
    /// Declared game-relative output directory.
    pub path: String,
    /// Regular files below the output.
    pub files: usize,
    /// Total bytes of those files.
    pub bytes: u64,
}

/// What `modn deploy` will do, without running the tool.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct DeployPlan {
    /// Registered game ID.
    pub game_id: String,
    /// Canonical installation root.
    pub installation: PathBuf,
    /// Declared game-relative tool path.
    pub tool: String,
    /// Canonical tool path inside the installation.
    pub tool_path: PathBuf,
    /// Arguments passed as separate `argv` elements.
    pub args: Vec<String>,
    /// Declared game-relative output directories.
    pub outputs: Vec<String>,
    /// Effective deadline of the run, in seconds.
    pub timeout_seconds: u64,
    /// Current contents of every declared output, in declaration order.
    pub existing: Vec<DeployOutputSummary>,
}

/// Build the validated deploy plan for `installation`.
///
/// Refuses when the selected module declares no deploy tool, the installation
/// does not pass the module policy, a transaction is pending, the timeout is
/// out of range, the tool is missing or unsafe, or an output contains a link.
/// Nothing is written.
///
/// # Errors
///
/// Returns [`ErrorCode::DeployUnsupported`], [`ErrorCode::PendingTransaction`],
/// [`ErrorCode::DeployFailed`], [`ErrorCode::DeployToolUnsafe`] or
/// [`ErrorCode::DeployOutputUnsafe`] for the conditions above.
#[must_use = "the plan describes what a run would do"]
pub fn plan_deploy(
    roots: &ManagerRoots,
    store: Option<&Store>,
    game_id: &str,
    installation: &Path,
    timeout_override: Option<u64>,
) -> Result<DeployPlan> {
    let selection = ModuleSelection::resolve(roots, game_id)?;
    let spec = game_modules::deploy_spec(&selection)?.ok_or_else(|| {
        coded(
            ErrorCode::DeployUnsupported,
            format!("DEPLOY_UNSUPPORTED: game module {game_id} declares no deploy tool"),
        )
    })?;
    let installation = discovery::validate_installation_for(&selection, installation)?;
    if let Some(store) = store {
        ensure_no_pending(store)?;
    }
    let timeout_seconds = effective_timeout(spec.timeout_seconds(), timeout_override)?;
    let tool_path = resolve_tool(&installation, spec.tool())?;
    let existing = measure_outputs(&installation, spec.outputs())?;
    Ok(DeployPlan {
        game_id: game_id.to_owned(),
        installation,
        tool: spec.tool().to_owned(),
        tool_path,
        args: spec.args().to_vec(),
        outputs: spec.outputs().to_vec(),
        timeout_seconds,
        existing,
    })
}

fn ensure_no_pending(store: &Store) -> Result<()> {
    let pending: bool = store.connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM pending_transactions)
             OR EXISTS(SELECT 1 FROM pending_stacks)",
        [],
        |row| row.get(0),
    )?;
    if pending {
        return Err(coded(
            ErrorCode::PendingTransaction,
            "PENDING_TRANSACTION: an unfinished transaction must be recovered first; run 'modn recover'",
        ));
    }
    Ok(())
}

fn effective_timeout(declared: u64, timeout_override: Option<u64>) -> Result<u64> {
    let Some(requested) = timeout_override else {
        return Ok(declared);
    };
    if requested == 0 || requested > declared {
        return Err(coded(
            ErrorCode::DeployFailed,
            format!(
                "DEPLOY_FAILED: --timeout must be between 1 and the module's {declared} seconds, not {requested}"
            ),
        ));
    }
    Ok(requested)
}

fn resolve_tool(installation: &Path, declared: &str) -> Result<PathBuf> {
    let candidate = installation.join(declared);
    let metadata = fs::symlink_metadata(&candidate).map_err(|error| {
        coded(
            ErrorCode::DeployToolUnsafe,
            format!("DEPLOY_TOOL_UNSAFE: cannot inspect deploy tool {declared:?}: {error}"),
        )
    })?;
    if is_link_or_reparse(&metadata) || !metadata.is_file() {
        return Err(coded(
            ErrorCode::DeployToolUnsafe,
            format!("DEPLOY_TOOL_UNSAFE: deploy tool {declared:?} is not a regular file"),
        ));
    }
    let path = candidate.canonicalize().map_err(|error| {
        coded(
            ErrorCode::DeployToolUnsafe,
            format!("DEPLOY_TOOL_UNSAFE: cannot resolve deploy tool {declared:?}: {error}"),
        )
    })?;
    if !path.starts_with(installation) {
        return Err(coded(
            ErrorCode::DeployToolUnsafe,
            format!(
                "DEPLOY_TOOL_UNSAFE: deploy tool {declared:?} resolves outside {}",
                installation.display()
            ),
        ));
    }
    let is_executable = path
        .extension()
        .and_then(OsStr::to_str)
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"));
    if !is_executable {
        return Err(coded(
            ErrorCode::DeployToolUnsafe,
            format!("DEPLOY_TOOL_UNSAFE: deploy tool {declared:?} is not an .exe file"),
        ));
    }
    Ok(path)
}

fn measure_outputs(installation: &Path, outputs: &[String]) -> Result<Vec<DeployOutputSummary>> {
    let files = walk_output_files(installation, outputs)?;
    let mut summaries = Vec::with_capacity(outputs.len());
    for output in outputs {
        let mut count = 0_usize;
        let mut bytes = 0_u64;
        for file in files
            .iter()
            .filter(|file| within_output(&file.relative, output))
        {
            let metadata = fs::metadata(&file.path)
                .with_context(|| format!("cannot inspect {}", file.path.display()))?;
            count += 1;
            bytes += metadata.len();
        }
        summaries.push(DeployOutputSummary {
            path: output.clone(),
            files: count,
            bytes,
        });
    }
    Ok(summaries)
}

/// Whether `relative` names a path at or below `output`.
fn within_output(relative: &str, output: &str) -> bool {
    relative == output
        || relative
            .strip_prefix(output)
            .is_some_and(|rest| rest.starts_with('/'))
}
