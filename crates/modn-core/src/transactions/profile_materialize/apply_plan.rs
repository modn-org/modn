use super::super::journal::{parse_root_kind, JournalFile, Roots};
use super::super::new_paths::NewPaths;
use super::super::restore::{self, RestoreCandidate};
use super::plan::{require_absent, require_current};
use super::types::{
    EntryEffect, MaterializeEntry, PreparedMaterialize, ProfileApply, ToggleAction, ToggleChange,
    WriteBack,
};
use crate::error::{coded, ErrorCode};
use crate::profile_priority;
use crate::state::{recorded_root, RootKind, Store};
use anyhow::Result;
use rusqlite::{params, OptionalExtension};
use std::collections::BTreeMap;
use std::path::Path;

struct Claim {
    root: RootKind,
    relative_path: String,
    package_id: String,
    archive_entry: String,
    blake3: String,
    bytes: u64,
}

struct Winner {
    relative_path: String,
    package_id: String,
    blake3: String,
    bytes: u64,
}

pub(in crate::transactions) struct PreparedApply {
    pub(in crate::transactions) report: ProfileApply,
    pub(in crate::transactions) prepared: PreparedMaterialize,
}

impl Store {
    pub(in crate::transactions) fn prepare_apply(
        &self,
        game: &Path,
        profile: Option<&str>,
        order: Option<&[String]>,
    ) -> Result<PreparedApply> {
        let game = self.transaction_root(game)?;
        let game_text = game.to_string_lossy();
        let row: Option<(String, String, i64)> = match profile {
            Some(name) => self
                .connection
                .query_row(
                    "SELECT id, name, active FROM profiles WHERE game_path=?1 AND name=?2",
                    params![game_text.as_ref(), name],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()?,
            None => self
                .connection
                .query_row(
                    "SELECT id, name, active FROM profiles WHERE game_path=?1 AND active=1",
                    [game_text.as_ref()],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()?,
        };
        let Some((profile_id, name, active)) = row else {
            let wanted = profile.map_or_else(
                || "an active profile".to_owned(),
                |name| format!("profile {name:?}"),
            );
            return Err(coded(
                ErrorCode::ProfileNotFound,
                format!("{wanted} does not exist for {}", game.display()),
            ));
        };
        let active = active != 0;
        let write_back = WriteBack::Apply {
            profile_id: profile_id.clone(),
            ranks: order.map(<[String]>::to_vec),
        };
        let mut result = PreparedApply {
            report: ProfileApply {
                profile: name,
                active,
                changes: Vec::new(),
            },
            prepared: PreparedMaterialize {
                roots: Roots {
                    game: game.clone(),
                    content: None,
                },
                entries: Vec::new(),
                write_back,
            },
        };
        if !active {
            return Ok(result);
        }
        let claims = self.read_claims(&game, &profile_id, order)?;
        let winners = self.read_winners(&game)?;
        let cache = restore::cache(self);
        let mut keys: Vec<(String, String)> = winners.keys().cloned().collect();
        for key in claims.keys() {
            if !winners.contains_key(key) {
                keys.push(key.clone());
            }
        }
        keys.sort();
        keys.dedup();
        if keys
            .iter()
            .any(|(root, _)| RootKind::from_label(root) == Some(RootKind::Content))
        {
            result.prepared.roots.content =
                recorded_root(&self.connection, &game, RootKind::Content)?;
        }
        let mut entries = Vec::new();
        let mut new_paths = NewPaths::of(self, &game)?;
        for (root, path_key) in keys {
            let group = claims.get(&(root.clone(), path_key.clone()));
            let stored = winners.get(&(root.clone(), path_key.clone()));
            let change = match (group.and_then(|group| group.first()), stored) {
                (Some(claim), Some(winner))
                    if winner.package_id == claim.package_id && winner.blake3 == claim.blake3 =>
                {
                    continue;
                }
                (Some(claim), Some(winner)) => {
                    let destination = result
                        .prepared
                        .roots
                        .target(claim.root, &claim.relative_path)?;
                    require_current(&destination, &winner.blake3)?;
                    Some(self.replace_entry(&cache, entries.len(), claim, Some(winner))?)
                }
                (Some(claim), None) => {
                    let destination = result
                        .prepared
                        .roots
                        .target(claim.root, &claim.relative_path)?;
                    require_absent(&destination)?;
                    new_paths.require_one_spelling(
                        &result.prepared.roots,
                        claim.root,
                        &claim.relative_path,
                    )?;
                    Some(self.replace_entry(&cache, entries.len(), claim, None)?)
                }
                (None, Some(winner)) => {
                    let kind = parse_root_kind(&root)?;
                    let destination = result.prepared.roots.target(kind, &winner.relative_path)?;
                    require_current(&destination, &winner.blake3)?;
                    Some(remove_entry(entries.len(), kind, winner))
                }
                (None, None) => None,
            };
            if let Some((entry, change)) = change {
                entries.push(entry);
                result.report.changes.push(change);
            }
        }
        result.prepared.entries = entries;
        Ok(result)
    }

    fn replace_entry(
        &self,
        cache: &crate::acquisition::ArchiveCache,
        ordinal: usize,
        claim: &Claim,
        winner: Option<&Winner>,
    ) -> Result<(MaterializeEntry, ToggleChange)> {
        let file = JournalFile {
            ordinal,
            root: claim.root,
            destination: claim.relative_path.clone(),
            archive_entry: claim.archive_entry.clone(),
            blake3: winner.map_or_else(String::new, |winner| winner.blake3.clone()),
            bytes: winner.map_or(0, |winner| winner.bytes),
        };
        let candidate = RestoreCandidate {
            package_id: claim.package_id.clone(),
            destination: claim.relative_path.clone(),
            archive_entry: claim.archive_entry.clone(),
            blake3: claim.blake3.clone(),
            bytes: claim.bytes,
        };
        let archive = restore::verified_archive(self, cache, &candidate)?
            .ok_or_else(|| restore::missing_archive(&candidate, &claim.relative_path))?;
        let (action, from, effect) = match winner {
            Some(winner) => (
                ToggleAction::Replace,
                Some(winner.package_id.clone()),
                EntryEffect::Replace {
                    new_bytes: candidate,
                    archive,
                },
            ),
            None => (
                ToggleAction::Create,
                None,
                EntryEffect::Create {
                    new_bytes: candidate,
                    archive,
                },
            ),
        };
        let change = ToggleChange {
            path: claim.relative_path.clone(),
            action,
            from,
            to: Some(claim.package_id.clone()),
        };
        Ok((
            MaterializeEntry {
                change: change.clone(),
                file,
                effect,
            },
            change,
        ))
    }

    fn read_claims(
        &self,
        game: &Path,
        profile_id: &str,
        order: Option<&[String]>,
    ) -> Result<BTreeMap<(String, String), Vec<Claim>>> {
        let paths = profile_priority::profile_paths(
            &self.connection,
            game.to_string_lossy().as_ref(),
            profile_id,
        )?;
        let mut groups: BTreeMap<(String, String), Vec<Claim>> = BTreeMap::new();
        for path in paths {
            let root = parse_root_kind(&path.root)?;
            let claims = path.claims.into_iter().map(|claim| Claim {
                root,
                relative_path: claim.relative_path,
                package_id: claim.package_id,
                archive_entry: claim.archive_entry,
                blake3: claim.blake3,
                bytes: claim.bytes,
            });
            groups
                .entry((root.label().to_owned(), path.path_key))
                .or_default()
                .extend(claims);
        }
        if let Some(order) = order {
            let positions: BTreeMap<&str, usize> = order
                .iter()
                .enumerate()
                .map(|(index, package)| (package.as_str(), index))
                .collect();
            for group in groups.values_mut() {
                group.sort_by_key(|claim| {
                    (
                        positions
                            .get(claim.package_id.as_str())
                            .copied()
                            .unwrap_or(usize::MAX),
                        claim.package_id.clone(),
                    )
                });
            }
        }
        Ok(groups)
    }

    fn read_winners(&self, game: &Path) -> Result<BTreeMap<(String, String), Winner>> {
        let mut statement = self.connection.prepare(
            "SELECT root, path_key, relative_path, package_id, blake3, bytes
             FROM managed_files WHERE game_path=?1",
        )?;
        let rows = statement
            .query_map([game.to_string_lossy().as_ref()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    Winner {
                        relative_path: row.get(2)?,
                        package_id: row.get(3)?,
                        blake3: row.get(4)?,
                        bytes: row.get::<_, i64>(5)? as u64,
                    },
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows
            .into_iter()
            .map(|(root, path_key, winner)| ((root, path_key), winner))
            .collect())
    }
}

fn remove_entry(
    ordinal: usize,
    root: RootKind,
    winner: &Winner,
) -> (MaterializeEntry, ToggleChange) {
    let change = ToggleChange {
        path: winner.relative_path.clone(),
        action: ToggleAction::Remove,
        from: Some(winner.package_id.clone()),
        to: None,
    };
    (
        MaterializeEntry {
            change: change.clone(),
            file: JournalFile {
                ordinal,
                root,
                destination: winner.relative_path.clone(),
                archive_entry: String::new(),
                blake3: winner.blake3.clone(),
                bytes: winner.bytes,
            },
            effect: EntryEffect::Remove,
        },
        change,
    )
}
