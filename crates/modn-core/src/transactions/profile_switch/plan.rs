//! The read-only diff of one profile switch.
//!
//! The current rows are the winners that the active profile materialized in
//! `managed_files`. The target winners are the highest-priority enabled
//! claimants of the target profile in `file_claims`. A path whose digest is
//! equal needs no write, whatever package owns the row.

use super::super::journal::parse_root_kind;
use super::super::verified_members::{
    missing_switch_error, Member, MemberCheck, MemberStatus, VerifiedMembers,
};
use super::refuse::{self, ProfileRef};
use super::{PathAction, PlannedPath, ProfileSwitchPlan, UnchangedPath};
use crate::error::{coded, ErrorCode};
use crate::profile_priority;
use crate::progress::OperationControl;
use crate::state::{RootKind, Store};
use anyhow::Result;
use rusqlite::{params, OptionalExtension};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

struct CurrentRow {
    relative_path: String,
    package_id: String,
    blake3: String,
    bytes: u64,
}

struct TargetRow {
    relative_path: String,
    package_id: String,
    archive_entry: String,
    blake3: String,
    bytes: u64,
}

/// A checked switch: the public plan plus the rows execution needs.
pub(crate) struct PreparedSwitch {
    pub(crate) plan: ProfileSwitchPlan,
    pub(crate) game: PathBuf,
    pub(crate) roots: super::super::journal::Roots,
    pub(crate) from: ProfileRef,
    pub(crate) to: ProfileRef,
    /// Writes in execution order; ordinals are `0..writes.len()`.
    pub(crate) writes: Vec<Write>,
    /// Removals in execution order; ordinals continue after the writes.
    pub(crate) removes: Vec<Remove>,
    /// One row for every path the target profile wins, unchanged paths included.
    pub(crate) winners: Vec<Winner>,
}

/// One write that execution stages from the package archive.
pub(crate) struct Write {
    pub(crate) ordinal: usize,
    pub(crate) root: RootKind,
    pub(crate) relative_path: String,
    pub(crate) package_id: String,
    pub(crate) archive_entry: String,
    pub(crate) blake3: String,
    pub(crate) bytes: u64,
    /// Current owner whose bytes this write replaces.
    pub(crate) replaces: Option<String>,
    pub(crate) replaces_blake3: Option<String>,
    pub(crate) replaces_bytes: Option<u64>,
    pub(crate) target: PathBuf,
}

/// One managed path that the target profile does not claim.
pub(crate) struct Remove {
    pub(crate) ordinal: usize,
    pub(crate) root: RootKind,
    pub(crate) relative_path: String,
    pub(crate) package_id: String,
    pub(crate) blake3: String,
    pub(crate) bytes: u64,
    pub(crate) target: PathBuf,
}

/// One managed row the commit records for the target profile.
pub(crate) struct Winner {
    pub(crate) root: RootKind,
    pub(crate) path_key: String,
    pub(crate) relative_path: String,
    pub(crate) package_id: String,
    pub(crate) archive_entry: String,
    pub(crate) blake3: String,
    pub(crate) bytes: u64,
}

pub(crate) fn plan(store: &Store, game: &Path, target: &str) -> Result<ProfileSwitchPlan> {
    Ok(prepare(store, game, target)?.plan)
}

pub(crate) fn prepare(store: &Store, game: &Path, target: &str) -> Result<PreparedSwitch> {
    let context = refuse::switchable(store, game, target)?;
    let game_path = context.game.to_string_lossy().into_owned();
    let game_id = game_id(store, &game_path)?;
    let current = read_current(store, &game_path, &context.from.id)?;
    let winners = read_winners(store, &game_path, &context.to.id)?;
    let mut remove = Vec::new();
    let mut writes = Vec::new();
    let mut unchanged = Vec::new();
    let mut rows = Vec::new();
    let keys: BTreeSet<(String, String)> = current.keys().chain(winners.keys()).cloned().collect();
    for key in keys {
        let root = parse_root_kind(&key.0)?;
        match (winners.get(&key), current.get(&key)) {
            (Some(winner), Some(row)) if row.blake3 == winner.blake3 => {
                unchanged.push(UnchangedPath {
                    root: key.0.clone(),
                    path: row.relative_path.clone(),
                });
                rows.push(winner_row(&key.0, &key.1, winner)?);
            }
            (Some(winner), row) => {
                let target = context.roots.target(root, &winner.relative_path)?;
                writes.push(Write {
                    ordinal: writes.len(),
                    root,
                    relative_path: winner.relative_path.clone(),
                    package_id: winner.package_id.clone(),
                    archive_entry: winner.archive_entry.clone(),
                    blake3: winner.blake3.clone(),
                    bytes: winner.bytes,
                    replaces: row.map(|row| row.package_id.clone()),
                    replaces_blake3: row.map(|row| row.blake3.clone()),
                    replaces_bytes: row.map(|row| row.bytes),
                    target,
                });
                rows.push(winner_row(&key.0, &key.1, winner)?);
            }
            (None, Some(row)) => {
                let target = context.roots.target(root, &row.relative_path)?;
                remove.push(Remove {
                    ordinal: remove.len(),
                    root,
                    relative_path: row.relative_path.clone(),
                    package_id: row.package_id.clone(),
                    blake3: row.blake3.clone(),
                    bytes: row.bytes,
                    target,
                });
            }
            (None, None) => {}
        }
    }
    refuse_archives(store, &writes)?;
    refuse_collisions(&writes)?;
    let from_members = members(store, &context.from.id)?;
    let to_members = members(store, &context.to.id)?;
    let plan = ProfileSwitchPlan {
        game: game_id,
        path: game_path,
        from: context.from.name.clone(),
        to: context.to.name.clone(),
        remove: remove.iter().map(planned_remove).collect(),
        write: writes.iter().map(planned_write).collect(),
        unchanged: unchanged.len(),
        unchanged_paths: unchanged,
        entering: to_members.difference(&from_members).cloned().collect(),
        leaving: from_members.difference(&to_members).cloned().collect(),
        bytes_to_write: writes.iter().map(|write| write.bytes).sum(),
    };
    for (index, remove) in remove.iter_mut().enumerate() {
        remove.ordinal = writes.len() + index;
    }
    Ok(PreparedSwitch {
        plan,
        game: context.game,
        roots: context.roots,
        from: context.from,
        to: context.to,
        writes,
        removes: remove,
        winners: rows,
    })
}

fn winner_row(root: &str, path_key: &str, row: &TargetRow) -> Result<Winner> {
    Ok(Winner {
        root: parse_root_kind(root)?,
        path_key: path_key.to_owned(),
        relative_path: row.relative_path.clone(),
        package_id: row.package_id.clone(),
        archive_entry: row.archive_entry.clone(),
        blake3: row.blake3.clone(),
        bytes: row.bytes,
    })
}

fn planned_remove(remove: &Remove) -> PlannedPath {
    PlannedPath {
        root: remove.root.label().to_owned(),
        path: remove.relative_path.clone(),
        action: PathAction::Remove,
        package: Some(remove.package_id.clone()),
        replaces: None,
        blake3: Some(remove.blake3.clone()),
        bytes: Some(remove.bytes),
    }
}

fn planned_write(write: &Write) -> PlannedPath {
    PlannedPath {
        root: write.root.label().to_owned(),
        path: write.relative_path.clone(),
        action: if write.replaces.is_some() {
            PathAction::Replace
        } else {
            PathAction::Write
        },
        package: Some(write.package_id.clone()),
        replaces: write.replaces.clone(),
        blake3: Some(write.blake3.clone()),
        bytes: Some(write.bytes),
    }
}

fn game_id(store: &Store, game_path: &str) -> Result<String> {
    Ok(store
        .connection
        .query_row(
            "SELECT game_id FROM game_installations WHERE path=?1 ORDER BY game_id",
            [game_path],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or_default())
}

fn members(store: &Store, profile_id: &str) -> Result<BTreeSet<String>> {
    let mut statement = store
        .connection
        .prepare("SELECT package_id FROM profile_packages WHERE profile_id=?1 AND enabled=1")?;
    let rows = statement
        .query_map([profile_id], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<BTreeSet<_>>>()?;
    Ok(rows)
}

fn read_current(
    store: &Store,
    game_path: &str,
    profile_id: &str,
) -> Result<BTreeMap<(String, String), CurrentRow>> {
    let mut statement = store.connection.prepare(
        "SELECT root, path_key, relative_path, package_id, blake3, bytes
         FROM managed_files WHERE game_path=?1 AND profile_id=?2",
    )?;
    let rows = statement
        .query_map(params![game_path, profile_id], |row| {
            Ok((
                (row.get::<_, String>(0)?, row.get::<_, String>(1)?),
                CurrentRow {
                    relative_path: row.get(2)?,
                    package_id: row.get(3)?,
                    blake3: row.get(4)?,
                    bytes: row.get::<_, i64>(5)? as u64,
                },
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows.into_iter().collect())
}

fn read_winners(
    store: &Store,
    game_path: &str,
    profile_id: &str,
) -> Result<BTreeMap<(String, String), TargetRow>> {
    let paths = profile_priority::profile_paths(&store.connection, game_path, profile_id)?;
    let mut winners = BTreeMap::new();
    for path in paths {
        let winner = path.winner();
        winners.insert(
            (path.root.clone(), path.path_key.clone()),
            TargetRow {
                relative_path: winner.relative_path.clone(),
                package_id: winner.package_id.clone(),
                archive_entry: winner.archive_entry.clone(),
                blake3: winner.blake3.clone(),
                bytes: winner.bytes,
            },
        );
    }
    Ok(winners)
}

/// Refuse when a written path has no verified archive member.
///
/// Every package that cannot supply its bytes is named once, so the user sees
/// the whole reacquisition list before any write.
fn refuse_archives(store: &Store, writes: &[Write]) -> Result<()> {
    let mut members = VerifiedMembers::new(store);
    let control = OperationControl::default();
    let mut missing: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for write in writes {
        let member = Member {
            package_id: &write.package_id,
            destination: &write.relative_path,
            archive_entry: &write.archive_entry,
            bytes: write.bytes,
            blake3: &write.blake3,
        };
        match members.check(member, MemberCheck::Digest, &control)? {
            MemberStatus::Verified { .. } => {}
            MemberStatus::Unavailable(_) => {
                missing
                    .entry(write.package_id.clone())
                    .or_default()
                    .push(write.relative_path.clone());
            }
        }
    }
    if missing.is_empty() {
        return Ok(());
    }
    Err(missing_switch_error(&missing))
}

/// Refuse to overwrite a file that no managed row owns.
fn refuse_collisions(writes: &[Write]) -> Result<()> {
    for write in writes.iter().filter(|write| write.replaces.is_none()) {
        match fs::symlink_metadata(&write.target) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Ok(_) => {
                return Err(coded(
                    ErrorCode::Conflict,
                    format!(
                        "CONFLICT: an unmanaged file occupies {} ({}); move it away before switching profiles",
                        write.relative_path,
                        write.target.display()
                    ),
                ))
            }
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}
