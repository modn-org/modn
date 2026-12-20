//! Restoring the next claimant's verified bytes when a winning package leaves.
//!
//! An uninstall of a package that wins a shared file must put the
//! next-highest-priority enabled claimant's bytes on disk. The archive that
//! supplies those bytes is checked in the plan phase: a missing or changed
//! archive refuses the whole operation before any disk change. Execution keeps
//! the removed winner's bytes in a `.tmp` witness and the restored bytes in a
//! `.restore` witness until the SQLite commit. Recovery puts the removed
//! winner back while the journal is pending and keeps the restored bytes once
//! it is committed.

use super::journal::JournalFile;
use super::staging::{stage_members, MemberRequest};
use crate::acquisition::ArchiveCache;
use crate::error::{coded, ErrorCode};
use crate::history::{archive_cache_for_state_root, verified_package_archive};
use crate::profile_priority;
use crate::state::Store;
use anyhow::Result;
use rusqlite::params;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// One shadowed claim that takes over a path when its winner leaves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RestoreCandidate {
    /// Package that keeps the claim.
    pub(super) package_id: String,
    /// Root-relative destination the claim covers.
    pub(super) destination: String,
    /// Archive member that supplies the verified bytes.
    pub(super) archive_entry: String,
    /// BLAKE3 digest the restored bytes must have.
    pub(super) blake3: String,
    /// Exact size of the restored bytes.
    pub(super) bytes: u64,
}

/// One restore row of a pending uninstall journal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PendingRestore {
    /// Claimant package whose bytes are written.
    pub(super) package_id: String,
    /// Archive member that supplies the bytes.
    pub(super) archive_entry: String,
    /// BLAKE3 digest of the bytes that were written.
    pub(super) blake3: String,
    /// Size of the bytes that were written.
    pub(super) bytes: u64,
}

/// A restore whose bytes are staged and verified, ready to place.
pub(super) struct StagedRestore {
    pub(super) candidate: RestoreCandidate,
    pub(super) staged: PathBuf,
}

/// The archive cache of the manager profile that holds `store`.
///
/// `MODN_CACHE` replaces the profile cache for every command, as it does for
/// downloads; an empty value keeps the profile cache.
pub(super) fn cache(store: &Store) -> ArchiveCache {
    archive_cache_for_state_root(&store.state_root)
}

/// The highest-priority enabled claimant of `file` in the active profile,
/// ignoring the packages in `excluding`.
pub(super) fn next_claim(
    store: &Store,
    game: &Path,
    file: &JournalFile,
    excluding: &BTreeSet<String>,
) -> Result<Option<RestoreCandidate>> {
    let path_key = super::ownership_key(&file.destination);
    let claims = profile_priority::active_path_claims(
        &store.connection,
        game.to_string_lossy().as_ref(),
        file.root.label(),
        &path_key,
    )?;
    Ok(claims
        .into_iter()
        .find(|claim| !excluding.contains(&claim.package_id))
        .map(|claim| RestoreCandidate {
            package_id: claim.package_id,
            destination: claim.relative_path,
            archive_entry: claim.archive_entry,
            blake3: claim.blake3,
            bytes: claim.bytes,
        }))
}

/// The verified archive that supplies `candidate`, if the cache holds one.
///
/// A catalog package is looked up by its recorded cache key. Any other package
/// is looked up by its pinned archive BLAKE3, so a verified payload with the
/// same bytes serves a manual or standalone install. Every hit is re-hashed by
/// the cache before it is returned.
pub(super) fn verified_archive(
    store: &Store,
    cache: &ArchiveCache,
    candidate: &RestoreCandidate,
) -> Result<Option<PathBuf>> {
    verified_package_archive(store, cache, &candidate.package_id)
}

/// Stage and verify the bytes of every restorable file, before any disk change.
///
/// `files` are the winner's journal files. A file without another claimant is
/// skipped. A needed archive that is missing or does not reproduce the claim's
/// digest refuses with [`ErrorCode::ProfileArchiveMissing`].
pub(super) fn stage_restores(
    store: &Store,
    game: &Path,
    files: &[JournalFile],
    staging: &Path,
    excluding: &BTreeSet<String>,
) -> Result<BTreeMap<usize, StagedRestore>> {
    let cache = cache(store);
    let restore_staging = staging.join("restore");
    let mut restores = BTreeMap::new();
    for file in files {
        let Some(candidate) = next_claim(store, game, file, excluding)? else {
            continue;
        };
        let Some(archive) = verified_archive(store, &cache, &candidate)? else {
            return Err(missing_archive(&candidate, &file.destination));
        };
        fs::create_dir_all(&restore_staging)?;
        let staged = stage_member(store, &archive, &candidate, &restore_staging, file.ordinal)?;
        restores.insert(file.ordinal, StagedRestore { candidate, staged });
    }
    Ok(restores)
}

pub(super) fn stage_member(
    store: &Store,
    archive: &Path,
    candidate: &RestoreCandidate,
    staging: &Path,
    ordinal: usize,
) -> Result<PathBuf> {
    let inspection = crate::archive::inspect(archive)?;
    if !inspection.format.is_installable() {
        return Err(missing_entry(
            candidate,
            "archive format cannot be installed",
        ));
    }
    let request = MemberRequest {
        ordinal,
        source: candidate.archive_entry.as_str(),
        bytes: candidate.bytes,
    };
    let staged = stage_members(archive, &inspection, &[request], staging, &store.control).map_err(
        |error| {
            if crate::error::code_of(&error) == Some(ErrorCode::Cancelled) {
                error
            } else {
                missing_entry(candidate, &format!("{error:#}"))
            }
        },
    )?;
    let member = staged
        .into_iter()
        .next()
        .ok_or_else(|| missing_entry(candidate, "archive entry is missing"))?;
    if member.bytes != candidate.bytes || member.blake3 != candidate.blake3 {
        return Err(missing_entry(candidate, "archive entry changed"));
    }
    Ok(member.path)
}

pub(super) fn missing_archive(candidate: &RestoreCandidate, destination: &str) -> anyhow::Error {
    coded(
        ErrorCode::ProfileArchiveMissing,
        format!(
            "PROFILE_ARCHIVE_MISSING: package {} has no verified archive in the cache to restore {}; run 'modn cache show' or reacquire the package",
            candidate.package_id, destination
        ),
    )
}

fn missing_entry(candidate: &RestoreCandidate, reason: &str) -> anyhow::Error {
    coded(
        ErrorCode::ProfileArchiveMissing,
        format!(
            "PROFILE_ARCHIVE_MISSING: package {} cannot restore {} from archive entry {}: {reason}; run 'modn cache show' or reacquire the package",
            candidate.package_id, candidate.destination, candidate.archive_entry
        ),
    )
}

/// Write the journal rows of the restores that will be placed.
pub(super) fn record_restores(
    store: &mut Store,
    id: &str,
    restores: &BTreeMap<usize, StagedRestore>,
) -> Result<()> {
    let tx = store.connection.transaction()?;
    for (ordinal, restore) in restores {
        tx.execute(
            "INSERT INTO pending_restores
             (transaction_id,ord,package_id,archive_entry,blake3,bytes)
             VALUES (?1,?2,?3,?4,?5,?6)",
            params![
                id,
                *ordinal as i64,
                restore.candidate.package_id,
                restore.candidate.archive_entry,
                restore.candidate.blake3,
                restore.candidate.bytes as i64
            ],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// The restore rows of one pending journal.
pub(super) fn pending_restores(store: &Store, id: &str) -> Result<BTreeMap<usize, PendingRestore>> {
    let mut statement = store.connection.prepare(
        "SELECT ord, package_id, archive_entry, blake3, bytes FROM pending_restores
         WHERE transaction_id=?1",
    )?;
    let rows = statement
        .query_map([id], |row| {
            Ok((
                row.get::<_, i64>(0)? as usize,
                PendingRestore {
                    package_id: row.get(1)?,
                    archive_entry: row.get(2)?,
                    blake3: row.get(3)?,
                    bytes: row.get::<_, i64>(4)? as u64,
                },
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows.into_iter().collect())
}
