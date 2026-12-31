use super::super::journal::{lock_store, parse_root_kind, JournalFile, Roots};
use super::super::new_paths::NewPaths;
use super::super::ownership_key;
use super::super::restore::{self, RestoreCandidate};
use super::super::verified_members::VerifiedMembers;
use super::plan::{profile_priority, require_absent, require_current};
use super::types::{
    EntryEffect, MaterializeEntry, PreparedMaterialize, ProfileToggle, ToggleAction, ToggleChange,
    WriteBack,
};
use crate::error::{coded, ErrorCode};
use crate::state::{recorded_root, RootKind, Store};
use anyhow::Result;
use rusqlite::{params, OptionalExtension};
use std::collections::BTreeSet;
use std::path::Path;

struct PreparedToggle {
    toggle: ProfileToggle,
    current_enabled: bool,
    materialize: PreparedMaterialize,
}

struct Membership {
    profile_id: String,
    active: bool,
    enabled: bool,
    priority: i64,
    joins: bool,
}

impl Store {
    /// Check a profile toggle and return the file changes it would make.
    ///
    /// This reads manager state and archive digests only. A missing archive or
    /// a drifted winner refuses before anything is written.
    pub fn plan_profile_toggle(
        &self,
        game: &Path,
        profile: &str,
        package: &str,
        enabled: bool,
    ) -> Result<ProfileToggle> {
        Ok(self
            .prepare_profile_toggle(game, profile, package, enabled)?
            .toggle)
    }

    /// Enable or disable `package` in `profile`, changing game files when the
    /// profile is active and the package wins or reclaims a path.
    ///
    /// Enabling a managed package that is not in `profile` adds it at the next
    /// priority, as an install does.
    pub fn profile_toggle(
        &mut self,
        game: &Path,
        profile: &str,
        package: &str,
        enabled: bool,
    ) -> Result<ProfileToggle> {
        let _guard = lock_store(self)?;
        self.ensure_idle()?;
        self.profile_toggle_with_fault_locked(game, profile, package, enabled, None)
    }

    pub(in crate::transactions) fn profile_toggle_with_fault_locked(
        &mut self,
        game: &Path,
        profile: &str,
        package: &str,
        enabled: bool,
        fault: Option<super::super::install::Fault>,
    ) -> Result<ProfileToggle> {
        let prepared = self.prepare_profile_toggle(game, profile, package, enabled)?;
        if prepared.materialize.entries.is_empty() {
            self.record_toggle_state(&prepared)?;
            return Ok(prepared.toggle);
        }
        let PreparedToggle {
            toggle,
            materialize,
            ..
        } = prepared;
        super::execute::execute_materialize(self, &materialize, fault)?;
        Ok(toggle)
    }

    fn prepare_profile_toggle(
        &self,
        game: &Path,
        profile: &str,
        package: &str,
        enabled: bool,
    ) -> Result<PreparedToggle> {
        let game = self.transaction_root(game)?;
        let game_text = game.to_string_lossy();
        let Membership {
            profile_id,
            active,
            enabled: current_enabled,
            priority,
            joins,
        } = self.toggled_membership(&game_text, profile, package, enabled)?;
        let toggle = ProfileToggle {
            profile: profile.to_owned(),
            package: package.to_owned(),
            enabled,
            active,
            changes: Vec::new(),
            unrestorable: Vec::new(),
        };
        let write_back = WriteBack::Toggle {
            profile_id: profile_id.clone(),
            package: package.to_owned(),
            enabled,
            joins,
        };
        let roots = Roots {
            game,
            content: None,
        };
        if current_enabled == enabled || !active {
            return Ok(PreparedToggle {
                toggle,
                current_enabled,
                materialize: PreparedMaterialize {
                    roots,
                    entries: Vec::new(),
                    write_back,
                },
            });
        }
        let mut prepared = PreparedToggle {
            toggle,
            current_enabled,
            materialize: PreparedMaterialize {
                roots,
                entries: Vec::new(),
                write_back,
            },
        };
        prepared.materialize.roots.content =
            if self.membership_has_content(&prepared, &profile_id)? {
                recorded_root(
                    &self.connection,
                    &prepared.materialize.roots.game,
                    RootKind::Content,
                )?
            } else {
                None
            };
        prepared.materialize.entries = if enabled {
            self.plan_enable(&prepared, &profile_id, package, priority)?
        } else {
            self.plan_disable(&prepared, package)?
        };
        prepared.toggle.changes = prepared
            .materialize
            .entries
            .iter()
            .map(|entry| entry.change.clone())
            .collect();
        prepared.toggle.unrestorable = restore::unrestorable(
            self,
            prepared
                .toggle
                .changes
                .iter()
                .filter_map(|change| change.from.as_deref()),
        )?;
        Ok(prepared)
    }

    fn toggled_membership(
        &self,
        game: &str,
        profile: &str,
        package: &str,
        enabled: bool,
    ) -> Result<Membership> {
        let member = self
            .connection
            .query_row(
                "SELECT profile.id, profile.active, member.enabled, member.priority
                 FROM profiles profile
                 JOIN profile_packages member ON member.profile_id = profile.id
                 WHERE profile.game_path=?1 AND profile.name=?2 AND member.package_id=?3",
                params![game, profile, package],
                |row| {
                    Ok(Membership {
                        profile_id: row.get(0)?,
                        active: row.get(1)?,
                        enabled: row.get(2)?,
                        priority: row.get(3)?,
                        joins: false,
                    })
                },
            )
            .optional()?;
        let joining = match member {
            None if enabled => self
                .connection
                .query_row(
                    "SELECT profile.id, profile.active,
                            (SELECT COALESCE(MAX(priority),-1)+1 FROM profile_packages
                             WHERE profile_id = profile.id)
                     FROM profiles profile
                     JOIN managed_packages package ON package.game_path = profile.game_path
                     WHERE profile.game_path=?1 AND profile.name=?2 AND package.id=?3",
                    params![game, profile, package],
                    |row| {
                        Ok(Membership {
                            profile_id: row.get(0)?,
                            active: row.get(1)?,
                            enabled: false,
                            priority: row.get(2)?,
                            joins: true,
                        })
                    },
                )
                .optional()?,
            member => member,
        };
        joining.ok_or_else(|| membership_not_found(self, game, profile, package))
    }

    fn membership_has_content(&self, prepared: &PreparedToggle, profile_id: &str) -> Result<bool> {
        let game_text = prepared.materialize.roots.game.to_string_lossy();
        Ok(self.connection.query_row(
            "SELECT EXISTS(
                 SELECT 1 FROM managed_files file
                 JOIN profile_packages member ON member.package_id = file.package_id
                 WHERE file.game_path=?1 AND member.profile_id=?2 AND file.root=?3
                 UNION
                 SELECT 1 FROM file_claims claim
                 JOIN profile_packages member ON member.package_id = claim.package_id
                 WHERE claim.game_path=?1 AND member.profile_id=?2 AND claim.root=?3
                 UNION
                 SELECT 1 FROM file_claims
                 WHERE game_path=?1 AND package_id=?4 AND root=?3)",
            params![
                game_text.as_ref(),
                profile_id,
                RootKind::Content.label(),
                prepared.toggle.package
            ],
            |row| row.get(0),
        )?)
    }

    fn record_toggle_state(&mut self, prepared: &PreparedToggle) -> Result<()> {
        if prepared.current_enabled == prepared.toggle.enabled {
            return Ok(());
        }
        let tx = self.connection.transaction()?;
        prepared.materialize.write_back.apply_state(&tx)?;
        tx.commit()?;
        Ok(())
    }

    fn plan_disable(
        &self,
        prepared: &PreparedToggle,
        package: &str,
    ) -> Result<Vec<MaterializeEntry>> {
        let game_text = prepared.materialize.roots.game.to_string_lossy();
        let mut statement = self.connection.prepare(
            "SELECT root, relative_path, archive_entry, blake3, bytes
             FROM managed_files WHERE game_path=?1 AND package_id=?2
             ORDER BY root, relative_path",
        )?;
        let rows = statement
            .query_map(params![game_text.as_ref(), package], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)? as u64,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let excluding = BTreeSet::from([package.to_owned()]);
        let mut members = VerifiedMembers::new(self);
        let mut entries = Vec::new();
        for (root, destination, archive_entry, blake3, bytes) in rows {
            let root = parse_root_kind(&root)?;
            let ordinal = entries.len();
            let file = JournalFile {
                ordinal,
                root,
                destination: destination.clone(),
                archive_entry,
                blake3,
                bytes,
            };
            let target = prepared.materialize.roots.target(root, &destination)?;
            require_current(&target, &file.blake3)?;
            if let Some(candidate) =
                restore::next_claim(self, &prepared.materialize.roots.game, &file, &excluding)?
            {
                let archive = members
                    .archive(&candidate.package_id)?
                    .ok_or_else(|| restore::missing_archive(&candidate, &destination))?;
                let to = candidate.package_id.clone();
                let change = ToggleChange {
                    path: destination,
                    action: ToggleAction::Restore,
                    from: Some(package.to_owned()),
                    to: Some(to),
                };
                entries.push(MaterializeEntry {
                    change,
                    file,
                    effect: EntryEffect::Restore {
                        new_bytes: candidate,
                        archive,
                    },
                });
            } else {
                let change = ToggleChange {
                    path: destination,
                    action: ToggleAction::Remove,
                    from: Some(package.to_owned()),
                    to: None,
                };
                entries.push(MaterializeEntry {
                    change,
                    file,
                    effect: EntryEffect::Remove,
                });
            }
        }
        Ok(entries)
    }

    fn plan_enable(
        &self,
        prepared: &PreparedToggle,
        profile_id: &str,
        package: &str,
        priority: i64,
    ) -> Result<Vec<MaterializeEntry>> {
        let game_text = prepared.materialize.roots.game.to_string_lossy();
        let mut statement = self.connection.prepare(
            "SELECT root, relative_path, archive_entry, blake3, bytes
             FROM file_claims WHERE game_path=?1 AND package_id=?2
             ORDER BY root, relative_path",
        )?;
        let claims = statement
            .query_map(params![game_text.as_ref(), package], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)? as u64,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let excluding = BTreeSet::from([package.to_owned()]);
        let mut members = VerifiedMembers::new(self);
        let mut entries = Vec::new();
        let mut new_paths = NewPaths::of(self, &prepared.materialize.roots.game)?;
        for (root, destination, archive_entry, blake3, bytes) in claims {
            let root = parse_root_kind(&root)?;
            let path_key = ownership_key(&destination);
            let winner: Option<(String, String, u64)> = self
                .connection
                .query_row(
                    "SELECT package_id, blake3, bytes FROM managed_files
                     WHERE game_path=?1 AND root=?2 AND path_key=?3",
                    params![game_text.as_ref(), root.label(), path_key],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get::<_, i64>(2)? as u64)),
                )
                .optional()?;
            let mut file = JournalFile {
                ordinal: entries.len(),
                root,
                destination: destination.clone(),
                archive_entry: archive_entry.clone(),
                blake3: String::new(),
                bytes: 0,
            };
            let claimant =
                restore::next_claim(self, &prepared.materialize.roots.game, &file, &excluding)?;
            if let Some(claimant) = &claimant {
                if priority <= profile_priority(self, profile_id, &claimant.package_id)? {
                    continue;
                }
            }
            let target = prepared.materialize.roots.target(root, &destination)?;
            let replaced = match winner {
                Some((winner_id, winner_blake3, winner_bytes)) if winner_id != package => {
                    file.blake3 = winner_blake3;
                    file.bytes = winner_bytes;
                    require_current(&target, &file.blake3)?;
                    Some(winner_id)
                }
                Some(_) => continue,
                None => {
                    require_absent(&target)?;
                    new_paths.require_one_spelling(
                        &prepared.materialize.roots,
                        root,
                        &destination,
                    )?;
                    None
                }
            };
            let new_bytes = RestoreCandidate {
                package_id: package.to_owned(),
                destination: destination.clone(),
                archive_entry,
                blake3,
                bytes,
            };
            let archive = members
                .archive(&new_bytes.package_id)?
                .ok_or_else(|| restore::missing_archive(&new_bytes, &destination))?;
            let (action, from, effect) = match replaced {
                Some(winner_id) => (
                    ToggleAction::Replace,
                    Some(winner_id),
                    EntryEffect::Replace { new_bytes, archive },
                ),
                None => (
                    ToggleAction::Create,
                    None,
                    EntryEffect::Create { new_bytes, archive },
                ),
            };
            entries.push(MaterializeEntry {
                change: ToggleChange {
                    path: destination,
                    action,
                    from,
                    to: Some(package.to_owned()),
                },
                file,
                effect,
            });
        }
        Ok(entries)
    }
}

fn membership_not_found(store: &Store, game: &str, profile: &str, package: &str) -> anyhow::Error {
    let exists: bool = store
        .connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM profiles WHERE game_path=?1 AND name=?2)",
            params![game, profile],
            |row| row.get(0),
        )
        .unwrap_or(false);
    if exists {
        coded(
            ErrorCode::PackageNotFound,
            format!("package {package:?} is not in profile {profile:?}"),
        )
    } else {
        coded(
            ErrorCode::ProfileNotFound,
            format!("profile {profile:?} does not exist for {game}"),
        )
    }
}
