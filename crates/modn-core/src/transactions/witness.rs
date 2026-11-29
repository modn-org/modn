//! Hard-link witness steps that every managed file move shares.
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
//! | install override, profile switch | `.backup` | `.tmp` |
//! | uninstall, profile toggle | `.tmp` | `.restore` |

use super::journal::digest;
use anyhow::{bail, Result};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::Path;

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

#[cfg(test)]
#[path = "witness_tests.rs"]
mod tests;
