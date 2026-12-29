// The slot names come from `journal.rs` and keep their per-kind meaning,
// because pending journals on disk use them (issue #243):
//
// | Journal kind | Old bytes kept in | New bytes placed through |
// | --- | --- | --- |
// | install override, profile switch | `.old` | `.tmp` |
// | uninstall, profile toggle/apply | `.tmp` | `.restore` |

use super::journal::{backup_path, digest, restore_path, temp_path, JournalStatus};
use crate::error::{coded, ErrorCode};
use anyhow::{bail, Context, Result};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WitnessSlots {
    Override,
    Restore,
}

impl WitnessSlots {
    pub(super) fn backup(self, dest: &Path, id: &str, ordinal: usize) -> Result<PathBuf> {
        match self {
            Self::Override => backup_path(dest, id, ordinal),
            Self::Restore => temp_path(dest, id, ordinal),
        }
    }

    pub(super) fn staged(self, dest: &Path, id: &str, ordinal: usize) -> Result<PathBuf> {
        match self {
            Self::Override => temp_path(dest, id, ordinal),
            Self::Restore => restore_path(dest, id, ordinal),
        }
    }
}

enum WitnessState {
    Missing,
    Verified,
}

pub(super) fn remove_witness(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

pub(super) fn file_matches(path: &Path, expected: &str) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => {
            Ok(digest(path)? == expected)
        }
        Ok(_) => Ok(false),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

pub(super) fn keep(dest: &Path, witness: &Path, blake3: &str) -> Result<bool> {
    fs::hard_link(dest, witness)?;
    Ok(same_file::is_same_file(dest, witness)? && digest(witness)? == blake3)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PlaceFailure {
    StagedSize,
    StagedDigest,
    DestinationDigest,
}

pub(super) fn place(
    staged: &Path,
    witness: &Path,
    dest: &Path,
    bytes: u64,
    blake3: &str,
) -> Result<std::result::Result<(), PlaceFailure>> {
    let mut input = File::open(staged)?;
    let mut output = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(witness)?;
    if io::copy(&mut input, &mut output)? != bytes {
        return Ok(Err(PlaceFailure::StagedSize));
    }
    output.sync_all()?;
    drop(output);
    if digest(witness)? != blake3 {
        return Ok(Err(PlaceFailure::StagedDigest));
    }
    fs::hard_link(witness, dest)?;
    if digest(dest)? != blake3 {
        return Ok(Err(PlaceFailure::DestinationDigest));
    }
    Ok(Ok(()))
}

pub(super) fn place_restore(
    staged: &Path,
    witness: &Path,
    dest: &Path,
    bytes: u64,
    blake3: &str,
) -> Result<()> {
    match place(staged, witness, dest, bytes, blake3)? {
        Ok(()) => Ok(()),
        Err(PlaceFailure::StagedSize) => bail!("restore staging size mismatch"),
        Err(PlaceFailure::StagedDigest) => bail!("restore staging digest mismatch"),
        Err(PlaceFailure::DestinationDigest) => {
            bail!("restored file digest mismatch: {}", dest.display())
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "recovery names the journal, slot layout, label, destination and both digests explicitly"
)]
pub(super) fn recover_replace(
    id: &str,
    status: JournalStatus,
    slots: WitnessSlots,
    label: &str,
    dest: &Path,
    ordinal: usize,
    old_blake3: &str,
    new_blake3: Option<&str>,
) -> Result<()> {
    let backup = slots.backup(dest, id, ordinal)?;
    let staged = slots.staged(dest, id, ordinal)?;
    if status == JournalStatus::Committed {
        remove_witness(&backup)?;
        remove_witness(&staged)?;
        return Ok(());
    }
    if status != JournalStatus::Pending {
        bail!("unknown transaction state for {id}");
    }
    let witness = check_witness(&backup, old_blake3, id, label)?;
    if matches!(witness, WitnessState::Missing) {
        if file_matches(dest, old_blake3)? {
            remove_witness(&staged)?;
            return Ok(());
        }
        return Err(coded(
            ErrorCode::Conflict,
            format!(
                "CONFLICT: transaction {id} has no {label} witness {} for {}; preserve the destination and repair manually",
                backup.display(),
                dest.display()
            ),
        ));
    }
    match fs::symlink_metadata(dest) {
        Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => {
            let current = digest(dest)?;
            if current == old_blake3 {
                remove_witness(&staged)?;
                remove_witness(&backup)?;
                return Ok(());
            }
            if new_blake3.is_some_and(|expected| !expected.is_empty() && current == expected) {
                fs::remove_file(dest)?;
            } else {
                return Err(coded(
                    ErrorCode::Conflict,
                    format!(
                        "CONFLICT: transaction {id} destination changed after the interrupted {label}; preserve {} and repair manually",
                        dest.display()
                    ),
                ));
            }
        }
        Ok(_) => {
            return Err(coded(
                ErrorCode::Conflict,
                format!(
                    "CONFLICT: transaction {id} destination is not a regular file; preserve {} and repair manually",
                    dest.display()
                ),
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    remove_witness(&staged)?;
    fs::hard_link(&backup, dest)
        .with_context(|| format!("cannot restore {} from its {label} witness", dest.display()))?;
    if digest(dest)? != old_blake3 {
        bail!(
            "transaction {id} restored a changed file; run 'modn doctor': {}",
            dest.display()
        );
    }
    remove_witness(&backup)?;
    Ok(())
}

pub(super) fn recover_create(
    id: &str,
    status: JournalStatus,
    slots: WitnessSlots,
    label: &str,
    dest: &Path,
    ordinal: usize,
    new_blake3: &str,
) -> Result<()> {
    let staged = slots.staged(dest, id, ordinal)?;
    if status == JournalStatus::Committed {
        remove_witness(&staged)?;
        return Ok(());
    }
    if status != JournalStatus::Pending {
        bail!("unknown transaction state for {id}");
    }
    let dest_present = match fs::symlink_metadata(dest) {
        Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => {
            if digest(dest)? != new_blake3 {
                return Err(coded(
                    ErrorCode::Conflict,
                    format!(
                        "CONFLICT: transaction {id} destination changed after the interrupted {label}; preserve {} and repair manually",
                        dest.display()
                    ),
                ));
            }
            true
        }
        Ok(_) => {
            return Err(coded(
                ErrorCode::Conflict,
                format!(
                    "CONFLICT: transaction {id} destination is not a regular file; preserve {} and repair manually",
                    dest.display()
                ),
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return Err(error.into()),
    };
    if dest_present {
        let witness = check_witness(&staged, new_blake3, id, label)?;
        fs::remove_file(dest)?;
        if matches!(witness, WitnessState::Verified) {
            remove_witness(&staged)?;
        }
    } else {
        remove_unfinished_staged(&staged, id, label)?;
    }
    Ok(())
}

fn check_witness(path: &Path, expected: &str, id: &str, label: &str) -> Result<WitnessState> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => {
            if digest(path)? != expected {
                return Err(coded(
                    ErrorCode::Conflict,
                    format!(
                        "CONFLICT: transaction {id} has a changed {label} witness {}; preserve it and repair manually",
                        path.display()
                    ),
                ));
            }
            Ok(WitnessState::Verified)
        }
        Ok(_) => Err(unsafe_witness_conflict(id, label, path)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(WitnessState::Missing),
        Err(error) => Err(error.into()),
    }
}

fn remove_unfinished_staged(path: &Path, id: &str, label: &str) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => remove_witness(path),
        Ok(_) => Err(unsafe_witness_conflict(id, label, path)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn unsafe_witness_conflict(id: &str, label: &str, path: &Path) -> anyhow::Error {
    coded(
        ErrorCode::Conflict,
        format!(
            "CONFLICT: transaction {id} has an unsafe {label} witness {}; preserve it and repair manually",
            path.display()
        ),
    )
}

#[cfg(test)]
#[path = "witness_tests.rs"]
mod tests;
