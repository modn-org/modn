//! Durable snapshots of declared deploy outputs.
//!
//! A snapshot stores the manifest, the exact pre-run bytes of every regular
//! file inside the declared outputs, and the set of directories that existed
//! before the tool ran. The snapshot is written under the manager state root
//! as `deploy-<random>`, so a crash cannot lose the evidence needed to restore
//! the game.
#![cfg_attr(not(test), allow(dead_code))]

use super::manifest::{directory_key, file_key, snapshot_file, write_manifest, PathKey};
#[cfg_attr(not(test), allow(unused_imports))]
pub(crate) use super::manifest::{
    load_manifest, DeployChangeAction, DeployFileChange, SnapshotDirectory, SnapshotFile,
    SnapshotManifest,
};
use crate::error::{coded, ErrorCode};
use crate::state::generated::GeneratedFileRecord;
use crate::transactions::journal::target_path;
use anyhow::{Context, Result};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use tempfile::Builder;

const OBJECTS: &str = "objects";

/// Counts of what one restore changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RestoreSummary {
    pub(crate) files_restored: usize,
    pub(crate) files_deleted: usize,
    pub(crate) directories_created: usize,
    pub(crate) directories_removed: usize,
}

/// Snapshot the declared `outputs` of `installation_root` before a deploy.
///
/// The snapshot directory is persisted only after every output has been
/// copied and the manifest has been written.
pub(crate) fn take(
    state_root: &Path,
    id: &str,
    game_id: &str,
    installation_root: &Path,
    outputs: &[String],
    generated_before: Vec<GeneratedFileRecord>,
) -> Result<PathBuf> {
    let staging = Builder::new().prefix("deploy-").tempdir_in(state_root)?;
    let snapshot_dir = staging.path().to_path_buf();
    let objects = snapshot_dir.join(OBJECTS);
    fs::create_dir(&objects)
        .with_context(|| format!("cannot create snapshot objects in {}", objects.display()))?;
    let current = walk_declared(installation_root, outputs)?;
    let mut files = Vec::with_capacity(current.files.len());
    for (ordinal, ((root, path), source)) in current.files.iter().enumerate() {
        let object = objects.join(ordinal.to_string());
        let (blake3, bytes) = copy_file(source, &object)?;
        files.push(SnapshotFile {
            ordinal,
            root: root.clone(),
            path: path.clone(),
            blake3,
            bytes,
        });
    }
    let manifest = SnapshotManifest {
        id: id.to_owned(),
        game_id: game_id.to_owned(),
        installation: installation_root.to_string_lossy().into_owned(),
        outputs: outputs.to_vec(),
        files,
        directories: current
            .directories
            .into_iter()
            .map(|(root, path)| SnapshotDirectory { root, path })
            .collect(),
        generated_before,
        changed: None,
    };
    write_manifest(&snapshot_dir, &manifest)?;
    let kept = staging.keep();
    debug_assert_eq!(kept, snapshot_dir);
    Ok(snapshot_dir)
}

/// Record the committed diff in the snapshot manifest.
///
/// The new manifest reaches its path by an atomic rename, so a crash keeps
/// either the old manifest or the complete new one.
pub(crate) fn record_changed(snapshot_dir: &Path, changed: &[DeployFileChange]) -> Result<()> {
    let mut manifest = load_manifest(snapshot_dir)?;
    manifest.changed = Some(changed.to_vec());
    write_manifest(snapshot_dir, &manifest)
}

/// Refuse to undo unless every changed path still matches the commit record.
///
/// No file is touched here. A missing or externally edited output, or a link
/// on any recorded path, refuses the undo before the first write.
pub(crate) fn verify_undo_preconditions(
    snapshot_dir: &Path,
    installation_root: &Path,
) -> Result<()> {
    let manifest = load_manifest(snapshot_dir)?;
    verify_changed(&manifest, installation_root)
}

/// Restore the exact pre-run state of every declared output.
///
/// Used after a failed, cancelled or crashed deploy. Files that the tool
/// created are deleted, every recorded file is restored from its verified
/// object, and the recorded directory set is reproduced.
pub(crate) fn restore_full(
    snapshot_dir: &Path,
    installation_root: &Path,
) -> Result<RestoreSummary> {
    let manifest = load_manifest(snapshot_dir)?;
    let objects = snapshot_dir.join(OBJECTS);
    for file in &manifest.files {
        verify_object(&objects, file)?;
    }
    let current = walk_declared(installation_root, &manifest.outputs)?;
    let expected_files: BTreeSet<PathKey> = manifest.files.iter().map(file_key).collect();
    let expected_directories: BTreeSet<PathKey> =
        manifest.directories.iter().map(directory_key).collect();
    let mut summary = RestoreSummary::default();
    for (key, target) in &current.files {
        if !expected_files.contains(key) {
            fs::remove_file(target)
                .with_context(|| format!("cannot remove {}", target.display()))?;
            summary.files_deleted += 1;
        }
    }
    for file in &manifest.files {
        let base = root_base(installation_root, &file.root)?;
        let target = resolve_target(&base, &file.path)?;
        write_object(&objects, file, &target)?;
        summary.files_restored += 1;
    }
    remove_extra_directories(
        installation_root,
        &current.directories,
        &expected_directories,
        &mut summary,
    )?;
    for directory in &manifest.directories {
        let base = root_base(installation_root, &directory.root)?;
        let target = resolve_target(&base, &directory.path)?;
        if !target.is_dir() {
            fs::create_dir_all(&target)
                .with_context(|| format!("cannot create {}", target.display()))?;
            summary.directories_created += 1;
        }
    }
    Ok(summary)
}

/// Reverse only the paths that the committed deploy changed.
///
/// Used by `modn undo`. The preconditions run first, so an externally edited
/// output refuses with [`ErrorCode::UndoConflict`] before anything is written.
/// Unrelated files and non-empty directories stay untouched.
pub(crate) fn restore_undo(
    snapshot_dir: &Path,
    installation_root: &Path,
) -> Result<RestoreSummary> {
    let manifest = load_manifest(snapshot_dir)?;
    verify_changed(&manifest, installation_root)?;
    let changed = manifest
        .changed
        .as_deref()
        .expect("verify_changed requires the change record");
    let objects = snapshot_dir.join(OBJECTS);
    for change in changed {
        if change.action != DeployChangeAction::Created {
            verify_object(&objects, snapshot_file(&manifest, change)?)?;
        }
    }
    let mut summary = RestoreSummary::default();
    for change in changed {
        let base = root_base(installation_root, &change.root)?;
        let target = resolve_target(&base, &change.path)?;
        match change.action {
            DeployChangeAction::Created => match fs::remove_file(&target) {
                Ok(()) => summary.files_deleted += 1,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            },
            DeployChangeAction::Replaced | DeployChangeAction::Deleted => {
                write_object(&objects, snapshot_file(&manifest, change)?, &target)?;
                summary.files_restored += 1;
            }
        }
    }
    let current = walk_declared(installation_root, &manifest.outputs)?;
    let expected_directories: BTreeSet<PathKey> =
        manifest.directories.iter().map(directory_key).collect();
    remove_extra_directories(
        installation_root,
        &current.directories,
        &expected_directories,
        &mut summary,
    )?;
    Ok(summary)
}

/// Delete snapshots of `installation` whose directory name is not kept.
///
/// Snapshots of other installations and directories without a readable
/// manifest are left alone.
pub(crate) fn prune(
    state_root: &Path,
    installation: &Path,
    keep_snapshot_names: &HashSet<String>,
) -> Result<usize> {
    let entries = match fs::read_dir(state_root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error.into()),
    };
    let mut removed = 0;
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("deploy-")
            || keep_snapshot_names.contains(&name)
            || !entry.file_type()?.is_dir()
        {
            continue;
        }
        let Ok(manifest) = load_manifest(&entry.path()) else {
            continue;
        };
        if Path::new(&manifest.installation) != installation {
            continue;
        }
        fs::remove_dir_all(entry.path())
            .with_context(|| format!("cannot remove snapshot {}", entry.path().display()))?;
        removed += 1;
    }
    Ok(removed)
}

struct CurrentState {
    files: BTreeMap<PathKey, PathBuf>,
    directories: BTreeSet<PathKey>,
}

fn walk_declared(installation_root: &Path, outputs: &[String]) -> Result<CurrentState> {
    let mut state = CurrentState {
        files: BTreeMap::new(),
        directories: BTreeSet::new(),
    };
    for output in outputs {
        let base = root_base(installation_root, "game")?;
        let path = resolve_target(&base, output)?;
        match fs::symlink_metadata(&path) {
            Ok(metadata) if !metadata.is_dir() => {
                return Err(unsafe_output(output, "is not a directory"));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        }
        walk_entry("game", output, &path, &mut state)?;
    }
    Ok(state)
}

fn walk_entry(root: &str, relative: &str, path: &Path, state: &mut CurrentState) -> Result<()> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    if is_link_or_reparse(&metadata) {
        return Err(unsafe_output(relative, "is a link or reparse point"));
    }
    if metadata.is_dir() {
        state
            .directories
            .insert((root.to_owned(), relative.to_owned()));
        let mut children = Vec::new();
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                return Err(unsafe_output(relative, "contains a name that is not UTF-8"));
            };
            children.push((name, entry.path()));
        }
        children.sort_by(|left, right| left.0.cmp(&right.0));
        for (name, child) in children {
            walk_entry(root, &format!("{relative}/{name}"), &child, state)?;
        }
    } else if metadata.is_file() {
        state
            .files
            .insert((root.to_owned(), relative.to_owned()), path.to_path_buf());
    } else {
        return Err(unsafe_output(
            relative,
            "is not a regular file or directory",
        ));
    }
    Ok(())
}

fn copy_file(source: &Path, destination: &Path) -> Result<(String, u64)> {
    let metadata = fs::symlink_metadata(source)?;
    if is_link_or_reparse(&metadata) || !metadata.is_file() {
        return Err(unsafe_output(
            &source.display().to_string(),
            "is not a regular file",
        ));
    }
    let mut reader = File::open(source)?;
    let mut writer = File::create(destination)?;
    let mut hasher = blake3::Hasher::new();
    let mut bytes = 0_u64;
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        writer.write_all(&buffer[..read])?;
        bytes += read as u64;
    }
    writer.flush()?;
    Ok((hasher.finalize().to_hex().to_string(), bytes))
}

fn verify_changed(manifest: &SnapshotManifest, installation_root: &Path) -> Result<()> {
    let changed = manifest.changed.as_deref().ok_or_else(|| {
        coded(
            ErrorCode::DeploySnapshotMissing,
            "deploy snapshot has no committed change record",
        )
    })?;
    for change in changed {
        let base = root_base(installation_root, &change.root)?;
        let target = resolve_target(&base, &change.path)?;
        match change.action {
            DeployChangeAction::Created | DeployChangeAction::Replaced => {
                let after = change.blake3_after.as_deref().ok_or_else(|| {
                    coded(
                        ErrorCode::DeploySnapshotMissing,
                        format!(
                            "deploy change record for {} has no after digest",
                            change.path
                        ),
                    )
                })?;
                match digest_file(&target) {
                    Ok(digest) if digest == after => {}
                    Ok(_) => {
                        return Err(undo_conflict(&change.path, "changed after the deploy"));
                    }
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {
                        return Err(undo_conflict(&change.path, "is missing after the deploy"));
                    }
                    Err(error) => return Err(error.into()),
                }
            }
            DeployChangeAction::Deleted => match fs::symlink_metadata(&target) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Ok(_) => {
                    return Err(undo_conflict(
                        &change.path,
                        "was deleted by the deploy but exists now",
                    ));
                }
                Err(error) => return Err(error.into()),
            },
        }
    }
    Ok(())
}

fn verify_object(objects: &Path, file: &SnapshotFile) -> Result<()> {
    let object = objects.join(file.ordinal.to_string());
    let digest = match digest_file(&object) {
        Ok(digest) => digest,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(coded(
                ErrorCode::DeploySnapshotMissing,
                format!("deploy snapshot object {} is missing", object.display()),
            ));
        }
        Err(error) => return Err(error.into()),
    };
    if digest != file.blake3 {
        return Err(coded(
            ErrorCode::DeployFailed,
            format!(
                "deploy snapshot object {} does not match its recorded BLAKE3",
                object.display()
            ),
        ));
    }
    Ok(())
}

fn write_object(objects: &Path, file: &SnapshotFile, target: &Path) -> Result<()> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}", parent.display()))?;
    }
    let object = objects.join(file.ordinal.to_string());
    let mut reader = File::open(&object)
        .with_context(|| format!("cannot read snapshot object {}", object.display()))?;
    let mut writer =
        File::create(target).with_context(|| format!("cannot restore {}", target.display()))?;
    io::copy(&mut reader, &mut writer)?;
    Ok(())
}

fn remove_extra_directories(
    installation_root: &Path,
    current: &BTreeSet<PathKey>,
    expected: &BTreeSet<PathKey>,
    summary: &mut RestoreSummary,
) -> Result<()> {
    let mut extra: Vec<&PathKey> = current.difference(expected).collect();
    extra.sort_by(|left, right| {
        depth(&right.1)
            .cmp(&depth(&left.1))
            .then_with(|| right.1.cmp(&left.1))
    });
    for (root, relative) in extra {
        let base = root_base(installation_root, root)?;
        let target = resolve_target(&base, relative)?;
        if remove_dir_if_empty(&target)? {
            summary.directories_removed += 1;
        }
    }
    Ok(())
}

fn remove_dir_if_empty(path: &Path) -> Result<bool> {
    match fs::read_dir(path) {
        Ok(mut entries) => {
            if entries.next().is_some() {
                return Ok(false);
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    }
    match fs::remove_dir(path) {
        Ok(()) => Ok(true),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::DirectoryNotEmpty
            ) =>
        {
            Ok(false)
        }
        Err(error) => Err(error.into()),
    }
}

fn resolve_target(base: &Path, relative: &str) -> Result<PathBuf> {
    target_path(base, relative).map_err(|error| {
        coded(
            ErrorCode::DeployOutputUnsafe,
            format!("deploy output path {relative} is unsafe: {error:#}"),
        )
    })
}

fn root_base(installation_root: &Path, root: &str) -> Result<PathBuf> {
    if root == "game" {
        return Ok(installation_root.to_path_buf());
    }
    Err(coded(
        ErrorCode::DeployOutputUnsafe,
        format!("deploy snapshot names unsupported installation root {root}"),
    ))
}

fn digest_file(path: &Path) -> io::Result<String> {
    let mut reader = File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    io::copy(&mut reader, &mut hasher)?;
    Ok(hasher.finalize().to_hex().to_string())
}

fn depth(path: &str) -> usize {
    path.bytes().filter(|byte| *byte == b'/').count()
}

fn is_link_or_reparse(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

fn unsafe_output(path: &str, reason: &str) -> anyhow::Error {
    coded(
        ErrorCode::DeployOutputUnsafe,
        format!("deploy output {path} {reason}"),
    )
}

fn undo_conflict(path: &str, reason: &str) -> anyhow::Error {
    coded(
        ErrorCode::UndoConflict,
        format!("UNDO_CONFLICT: deploy output {path} {reason}; no change made"),
    )
}
