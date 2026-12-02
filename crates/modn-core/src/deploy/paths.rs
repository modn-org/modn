use crate::error::{coded, ErrorCode};
use crate::transactions::journal::target_path;
use anyhow::Result;
use std::path::{Path, PathBuf};

pub(super) fn resolve_target(base: &Path, relative: &str) -> Result<PathBuf> {
    target_path(base, relative).map_err(|error| {
        coded(
            ErrorCode::DeployOutputUnsafe,
            format!("deploy output path {relative} is unsafe: {error:#}"),
        )
    })
}

pub(super) fn root_base(installation_root: &Path, root: &str) -> Result<PathBuf> {
    if root == "game" {
        return Ok(installation_root.to_path_buf());
    }
    Err(coded(
        ErrorCode::DeployOutputUnsafe,
        format!("deploy snapshot names unsupported installation root {root}"),
    ))
}

pub(super) fn unsafe_output(path: &str, reason: &str) -> anyhow::Error {
    coded(
        ErrorCode::DeployOutputUnsafe,
        format!("deploy output {path} {reason}"),
    )
}
