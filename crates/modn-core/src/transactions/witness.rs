//! Hard-link witness steps and recovery shared by every managed file transition.
//!
//! A witness is a second hard link (or a verified copy) beside a destination.
//! `modn recover` reads it to roll an interrupted move back or forward, so a
//! witness is removed only after its journal step is final.
//!
//! The slot names come from `journal.rs` and keep their per-kind meaning,
//! because pending journals on disk use them (issue #243):
//!
//! | Journal kind | Old bytes kept in | New bytes placed through |
//! | --- | --- | --- |
//! | install override, profile switch | `.old` | `.tmp` |
//! | uninstall, profile toggle/apply | `.tmp` | `.restore` |

use super::journal::{backup_path, digest, restore_path, temp_path};
use crate::error::{coded, ErrorCode};
use anyhow::{bail, Context, Result};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

/// Witness slot naming for one transaction kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WitnessSlots {
    /// Install overrides and profile switches: `.old` (backup) and `.tmp` (new).
    Override,
    /// Uninstalls and profile toggles/applies: `.tmp` (backup) and `.restore` (new).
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

/// Remove a witness; a witness that is already gone counts as removed.
pub(super) fn remove_witness(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

/// Whether `path` is a regular file, not a link, with the BLAKE3 `expected`.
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

/// Hard-link `dest` to `witness` and report whether the witness is the same
/// file with the BLAKE3 `blake3`.
///
/// The caller removes `dest` only after this returns `true`; on `false` it
/// refuses with its own error and keeps both files.
pub(super) fn keep(dest: &Path, witness: &Path, blake3: &str) -> Result<bool> {
    fs::hard_link(dest, witness)?;
    Ok(same_file::is_same_file(dest, witness)? && digest(witness)? == blake3)
}

/// The check that failed while placing staged bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PlaceFailure {
    /// The staged copy did not hold the expected byte count.
    StagedSize,
    /// The staged copy did not hash to the expected digest.
    StagedDigest,
    /// The destination did not hash to the expected digest after the link.
    DestinationDigest,
}

/// Copy `staged` to a new `witness`, verify its size and digest, then
/// hard-link it to `dest` and verify the destination.
///
/// The outer `Result` carries I/O errors. The inner one names the check that
/// failed, so the caller can refuse in its own words.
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

/// [`place`] for a restored claimant's bytes, refusing in the words that
/// uninstall and profile toggle share.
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

/// Recover one witnessed `Replace` or `Remove` transition.
///
/// When `new_blake3` is `None`, the transition is a pure removal (no new bytes
/// were placed). On `committed`, both witnesses are removed. On `pending`,
/// the destination is restored to `old_blake3` from the backup witness, and
/// any destination or witness that is a symlink or holds unexpected bytes
/// returns `ErrorCode::Conflict` without modifying it.
#[expect(
    clippy::too_many_arguments,
    reason = "recovery names the journal, slot layout, label, destination and both digests explicitly"
)]
pub(super) fn recover_replace(
    id: &str,
    status: &str,
    slots: WitnessSlots,
    label: &str,
    dest: &Path,
    ordinal: usize,
    old_blake3: &str,
    new_blake3: Option<&str>,
) -> Result<()> {
    let backup = slots.backup(dest, id, ordinal)?;
    let staged = slots.staged(dest, id, ordinal)?;
    if status == "committed" {
        remove_witness(&backup)?;
        remove_witness(&staged)?;
        return Ok(());
    }
    if status != "pending" {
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

/// Recover one witnessed `Create` transition (no previous owner).
///
/// On `committed`, the staged witness is removed. On `pending`:
/// - when `dest` is present, it and any staged witness must match `new_blake3`
///   before removing `dest` and cleaning up the witness;
/// - when `dest` is absent, a regular non-symlink staged file is removed as an
///   unfinished copy from an interrupted placement, while symlinks or
///   non-regular witnesses return `ErrorCode::Conflict` without modification.
pub(super) fn recover_create(
    id: &str,
    status: &str,
    slots: WitnessSlots,
    label: &str,
    dest: &Path,
    ordinal: usize,
    new_blake3: &str,
) -> Result<()> {
    let staged = slots.staged(dest, id, ordinal)?;
    if status == "committed" {
        remove_witness(&staged)?;
        return Ok(());
    }
    if status != "pending" {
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
