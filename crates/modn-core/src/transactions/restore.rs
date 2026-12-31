use super::journal::JournalFile;
use super::verified_members::{self, Member, VerifiedMembers};
use crate::acquisition::ArchiveCache;
use crate::profile_priority;
use crate::progress::OperationControl;
use crate::state::Store;
use anyhow::Result;
use rusqlite::params;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RestoreCandidate {
    pub(super) package_id: String,
    pub(super) destination: String,
    pub(super) archive_entry: String,
    pub(super) blake3: String,
    pub(super) bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PendingRestore {
    pub(super) package_id: String,
    pub(super) archive_entry: String,
    pub(super) blake3: String,
    pub(super) bytes: u64,
}

impl RestoreCandidate {
    fn member(&self) -> Member<'_> {
        Member {
            package_id: &self.package_id,
            destination: &self.destination,
            archive_entry: &self.archive_entry,
            bytes: self.bytes,
            blake3: &self.blake3,
        }
    }
}

pub(super) struct StagedRestore {
    pub(super) candidate: RestoreCandidate,
    pub(super) staged: PathBuf,
}

pub(super) fn cache(store: &Store) -> ArchiveCache {
    verified_members::cache(store)
}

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

pub(super) fn unrestorable<'a>(
    store: &Store,
    packages: impl IntoIterator<Item = &'a str>,
) -> Result<Vec<String>> {
    let mut pins = BTreeMap::new();
    let mut statement = store
        .connection
        .prepare("SELECT archive_blake3 FROM managed_packages WHERE id=?1")?;
    for package in packages.into_iter().collect::<BTreeSet<_>>() {
        let pin: String = statement.query_row([package], |row| row.get(0))?;
        let digest = pin.strip_prefix("blake3:").unwrap_or(&pin).to_owned();
        pins.insert(package.to_owned(), digest);
    }
    let listed = cache(store).listed(&pins.values().cloned().collect())?;
    Ok(pins
        .into_iter()
        .filter(|(_, digest)| !listed.contains(digest))
        .map(|(package, _)| package)
        .collect())
}

pub(super) fn stage_restores(
    store: &Store,
    game: &Path,
    files: &[JournalFile],
    staging: &Path,
    excluding: &BTreeSet<String>,
) -> Result<BTreeMap<usize, StagedRestore>> {
    let mut members = VerifiedMembers::new(store);
    let mut candidates = Vec::new();
    for file in files {
        let Some(candidate) = next_claim(store, game, file, excluding)? else {
            continue;
        };
        if members.archive(&candidate.package_id)?.is_none() {
            return Err(missing_archive(&candidate, &file.destination));
        }
        candidates.push((file.ordinal, candidate));
    }
    stage_candidates(
        &mut members,
        candidates,
        &staging.join("restore"),
        &store.control,
    )
}

pub(super) fn stage_candidates(
    members: &mut VerifiedMembers<'_>,
    candidates: Vec<(usize, RestoreCandidate)>,
    staging: &Path,
    control: &OperationControl,
) -> Result<BTreeMap<usize, StagedRestore>> {
    if candidates.is_empty() {
        return Ok(BTreeMap::new());
    }
    fs::create_dir_all(staging)?;
    let ordinals: Vec<usize> = candidates.iter().map(|(ordinal, _)| *ordinal).collect();
    let requests: Vec<Member<'_>> = candidates
        .iter()
        .map(|(_, candidate)| candidate.member())
        .collect();
    let staged = members.stage_all(&requests, &ordinals, staging, control)?;
    Ok(candidates
        .into_iter()
        .zip(staged)
        .map(|((ordinal, candidate), staged)| (ordinal, StagedRestore { candidate, staged }))
        .collect())
}

pub(super) fn missing_archive(candidate: &RestoreCandidate, destination: &str) -> anyhow::Error {
    verified_members::missing_archive_error(&candidate.package_id, destination)
}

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
