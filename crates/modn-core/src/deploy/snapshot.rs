use super::manifest::{directory_key, file_key, snapshot_file, write_manifest, PathKey};
#[cfg_attr(not(test), allow(unused_imports))]
pub(crate) use super::manifest::{
    load_manifest, DeployChangeAction, DeployFileChange, SnapshotDirectory, SnapshotFile,
    SnapshotManifest,
};
use super::paths::{resolve_target, root_base, unsafe_output};
use super::walk::{is_link_or_reparse, walk_declared};
use super::GeneratedFileRecord;
pub(crate) use super::RestoreSummary;
use crate::error::{coded, ErrorCode};
use crate::planning::case_collision;
use crate::planning::disk_names::DiskNames;
use anyhow::{Context, Result};
use std::collections::{BTreeSet, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use tempfile::Builder;

const OBJECTS: &str = "objects";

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

pub(super) fn adopt_directory_id(snapshot_dir: &Path) -> Result<SnapshotManifest> {
    let mut manifest = load_manifest(snapshot_dir)?;
    manifest.id = snapshot_dir
        .file_name()
        .context("deploy snapshot directory has no name")?
        .to_string_lossy()
        .into_owned();
    write_manifest(snapshot_dir, &manifest)?;
    Ok(manifest)
}

pub(crate) fn record_changed(snapshot_dir: &Path, changed: &[DeployFileChange]) -> Result<()> {
    let mut manifest = load_manifest(snapshot_dir)?;
    manifest.changed = Some(changed.to_vec());
    write_manifest(snapshot_dir, &manifest)
}

pub(crate) fn verify_undo_preconditions(
    snapshot_dir: &Path,
    installation_root: &Path,
) -> Result<()> {
    let manifest = load_manifest(snapshot_dir)?;
    verify_changed(&manifest, installation_root)
}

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
    remove_extra_directories(
        installation_root,
        &current.directories,
        &expected_directories,
        &mut summary,
    )?;
    for file in &manifest.files {
        let base = root_base(installation_root, &file.root)?;
        let target = resolve_target(&base, &file.path)?;
        write_object(&objects, file, &target)?;
        summary.files_restored += 1;
    }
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
    let created: HashSet<&str> = changed
        .iter()
        .filter(|change| change.action == DeployChangeAction::Created)
        .map(|change| change.path.as_str())
        .collect();
    let mut allowed = names_before(manifest);
    let mut disk = DiskNames::default();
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
                    Ok((digest, _)) if digest == after => {}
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
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    while let Some(found) = disk.second_name_beside(&base, &change.path, &allowed) {
                        let folders =
                            walk_declared(installation_root, &manifest.outputs)?.directories;
                        let goes = |path: &str| {
                            created.contains(path)
                                || folders.contains(&(change.root.clone(), path.to_owned()))
                        };
                        if stays_after_undo(&base, &found, &goes)? {
                            let reason = format!(
                                "cannot come back: {}: {}",
                                case_collision::CODE,
                                case_collision::same_name_message(&change.path, &found)
                            );
                            return Err(undo_conflict(&change.path, &reason));
                        }
                        allowed.insert(found);
                    }
                }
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

fn names_before(manifest: &SnapshotManifest) -> HashSet<String> {
    let files = manifest.files.iter().map(|file| &file.path);
    let folders = manifest.directories.iter().map(|folder| &folder.path);
    files
        .chain(folders)
        .flat_map(|path| case_collision::prefixes(path).map(str::to_owned))
        .collect()
}

fn stays_after_undo(base: &Path, relative: &str, goes: &dyn Fn(&str) -> bool) -> Result<bool> {
    let path = base.join(relative);
    if !goes(relative) {
        return Ok(true);
    }
    if !fs::symlink_metadata(&path)?.is_dir() {
        return Ok(false);
    }
    for entry in fs::read_dir(&path)? {
        let name = entry?.file_name();
        let Some(name) = name.to_str() else {
            return Ok(true);
        };
        if stays_after_undo(base, &format!("{relative}/{name}"), goes)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn verify_object(objects: &Path, file: &SnapshotFile) -> Result<()> {
    let object = objects.join(file.ordinal.to_string());
    let digest = match digest_file(&object) {
        Ok((digest, _)) => digest,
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

pub(super) fn digest_file(path: &Path) -> io::Result<(String, u64)> {
    let mut reader = File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    let bytes = io::copy(&mut reader, &mut hasher)?;
    Ok((hasher.finalize().to_hex().to_string(), bytes))
}

fn depth(path: &str) -> usize {
    path.bytes().filter(|byte| *byte == b'/').count()
}

fn undo_conflict(path: &str, reason: &str) -> anyhow::Error {
    coded(
        ErrorCode::UndoConflict,
        format!("UNDO_CONFLICT: deploy output {path} {reason}; no change made"),
    )
}
