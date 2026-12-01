//! Persisted manifest of one deploy snapshot.
//!
//! The manifest names every file and directory that existed inside the
//! declared outputs before the deploy ran, and keeps the exact
//! `generated_files` rows of the installation. The commit adds the exact diff.
#![cfg_attr(not(test), allow(dead_code))]

use crate::error::{coded, ErrorCode};
use crate::state::generated::GeneratedFileRecord;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

const MANIFEST: &str = "manifest.json";

pub(super) type PathKey = (String, String);

/// Persisted description of one deploy snapshot.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct SnapshotManifest {
    pub(crate) id: String,
    pub(crate) game_id: String,
    pub(crate) installation: String,
    pub(crate) outputs: Vec<String>,
    pub(crate) files: Vec<SnapshotFile>,
    pub(crate) directories: Vec<SnapshotDirectory>,
    pub(crate) generated_before: Vec<GeneratedFileRecord>,
    /// Exact diff of the committed deploy; absent until the commit records it.
    pub(crate) changed: Option<Vec<DeployFileChange>>,
}

/// One regular file that existed before the deploy ran.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct SnapshotFile {
    pub(crate) ordinal: usize,
    pub(crate) root: String,
    pub(crate) path: String,
    pub(crate) blake3: String,
    pub(crate) bytes: u64,
}

/// One directory that existed before the deploy ran.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct SnapshotDirectory {
    pub(crate) root: String,
    pub(crate) path: String,
}

/// What the deploy did to one path.
#[expect(
    clippy::exhaustive_enums,
    reason = "the three file actions are one closed serialized wire format"
)]
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeployChangeAction {
    /// The deploy created the file.
    Created,
    /// The deploy replaced the file contents.
    Replaced,
    /// The deploy deleted the file.
    Deleted,
}

/// One path that the committed deploy created, replaced or deleted.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct DeployFileChange {
    /// Installation root label, always `game` today.
    pub root: String,
    /// Root-relative path.
    pub path: String,
    /// What the deploy did to the path.
    pub action: DeployChangeAction,
    /// Content digest before the deploy, when the file existed.
    pub blake3_before: Option<String>,
    /// Content digest after the deploy, when the file remains.
    pub blake3_after: Option<String>,
    /// Size after the deploy, when the file remains.
    pub bytes_after: Option<u64>,
}

/// Read and validate a snapshot manifest.
pub(crate) fn load_manifest(snapshot_dir: &Path) -> Result<SnapshotManifest> {
    let path = snapshot_dir.join(MANIFEST);
    let contents = fs::read(&path).map_err(|error| {
        coded(
            ErrorCode::DeploySnapshotMissing,
            format!("deploy snapshot {} is unreadable: {error}", path.display()),
        )
    })?;
    serde_json::from_slice(&contents).map_err(|error| {
        coded(
            ErrorCode::DeploySnapshotMissing,
            format!("deploy snapshot {} is corrupt: {error}", path.display()),
        )
    })
}

/// Publish a manifest through an atomic rename.
pub(super) fn write_manifest(snapshot_dir: &Path, manifest: &SnapshotManifest) -> Result<()> {
    let contents = serde_json::to_vec_pretty(manifest)?;
    let temp = snapshot_dir.join("manifest.json.tmp");
    fs::write(&temp, contents).with_context(|| format!("cannot write {}", temp.display()))?;
    let target = snapshot_dir.join(MANIFEST);
    fs::rename(&temp, &target).with_context(|| format!("cannot publish {}", target.display()))
}

/// The recorded before-state of the file that `change` touched.
pub(super) fn snapshot_file<'a>(
    manifest: &'a SnapshotManifest,
    change: &DeployFileChange,
) -> Result<&'a SnapshotFile> {
    manifest
        .files
        .iter()
        .find(|file| file.root == change.root && file.path == change.path)
        .ok_or_else(|| {
            coded(
                ErrorCode::DeploySnapshotMissing,
                format!("deploy snapshot has no before-bytes for {}", change.path),
            )
        })
}

pub(super) fn file_key(file: &SnapshotFile) -> PathKey {
    (file.root.clone(), file.path.clone())
}

pub(super) fn directory_key(directory: &SnapshotDirectory) -> PathKey {
    (directory.root.clone(), directory.path.clone())
}
