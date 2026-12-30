use super::super::journal::{digest, lock_store, parse_root_kind, JournalFile, Roots};
use super::super::new_paths::NewPaths;
use super::super::restore::{self, RestoreCandidate};
use super::super::verified_members::VerifiedMembers;
use super::types::{
    EntryEffect, MaterializeEntry, PackageRepair, PreparedMaterialize, ToggleAction, ToggleChange,
    WriteBack,
};
use crate::error::{coded, ErrorCode};
use crate::state::{resolve_root, RootKind, Store};
use anyhow::Result;
use rusqlite::params;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

enum OnDisk {
    Intact,
    Missing,
    Changed { blake3: String, bytes: u64 },
}

impl Store {
    /// Plan the repair of the files that `package` has in the game.
    ///
    /// A repair writes each file that is missing or that changed after Modn
    /// wrote it, from the verified archive of the package. The stored winners
    /// and the profiles stay as they are.
    ///
    /// # Errors
    ///
    /// Refuses when the package is unknown, when the archive cache has no
    /// verified archive that a file needs, or when a link or a directory is in
    /// the place of a file.
    pub fn plan_package_repair(&self, game: &Path, package: &str) -> Result<PackageRepair> {
        let prepared = self.prepare_repair(game, package)?;
        Ok(report(package, &prepared))
    }

    /// Write the files of `package` that are missing or changed.
    ///
    /// `expected_changed` is the number of changed files that the caller
    /// agreed to replace. `None` agrees to any number.
    ///
    /// # Errors
    ///
    /// Refuses as [`Self::plan_package_repair`] does, and when a repair would
    /// replace another number of changed files. After any failure, each file is as it was before the
    /// call.
    pub fn repair_package(
        &mut self,
        game: &Path,
        package: &str,
        expected_changed: Option<usize>,
    ) -> Result<PackageRepair> {
        let _guard = lock_store(self)?;
        self.ensure_idle()?;
        self.repair_package_with_fault_locked(game, package, expected_changed, None)
    }

    pub(in crate::transactions) fn repair_package_with_fault_locked(
        &mut self,
        game: &Path,
        package: &str,
        expected_changed: Option<usize>,
        fault: Option<super::super::install::Fault>,
    ) -> Result<PackageRepair> {
        let prepared = self.prepare_repair(game, package)?;
        if !prepared.entries.is_empty() {
            check_changed(&prepared, expected_changed)?;
            super::execute::execute_materialize(self, &prepared, fault)?;
        }
        Ok(report(package, &prepared))
    }

    fn prepare_repair(&self, game: &Path, package: &str) -> Result<PreparedMaterialize> {
        let game = self.transaction_root(game)?;
        let files = self.files_in_game(&game, package)?;
        let content = if files.iter().any(|(root, _)| *root == RootKind::Content) {
            Some(self.content_root_to_repair(&game)?)
        } else {
            None
        };
        let mut new_paths = NewPaths::of(self, &game)?;
        let roots = Roots { game, content };
        let mut members = VerifiedMembers::new(self);
        let mut entries = Vec::new();
        for (root, new_bytes) in files {
            let destination = new_bytes.destination.clone();
            let (action, old_blake3, old_bytes) =
                match on_disk(&roots.target(root, &destination)?, &new_bytes.blake3)? {
                    OnDisk::Intact => continue,
                    OnDisk::Missing => {
                        new_paths.require_one_spelling(&roots, root, &destination)?;
                        (ToggleAction::Create, String::new(), 0)
                    }
                    OnDisk::Changed { blake3, bytes } => (ToggleAction::Replace, blake3, bytes),
                };
            let archive = members
                .archive(&new_bytes.package_id)?
                .ok_or_else(|| restore::missing_archive(&new_bytes, &destination))?;
            entries.push(MaterializeEntry {
                change: ToggleChange {
                    path: destination.clone(),
                    action,
                    from: (action == ToggleAction::Replace).then(|| package.to_owned()),
                    to: Some(package.to_owned()),
                },
                file: JournalFile {
                    ordinal: entries.len(),
                    root,
                    destination,
                    archive_entry: new_bytes.archive_entry.clone(),
                    blake3: old_blake3,
                    bytes: old_bytes,
                },
                effect: if action == ToggleAction::Create {
                    EntryEffect::Create { new_bytes, archive }
                } else {
                    EntryEffect::Replace { new_bytes, archive }
                },
            });
        }
        Ok(PreparedMaterialize {
            roots,
            entries,
            write_back: WriteBack::Repair,
        })
    }

    fn content_root_to_repair(&self, game: &Path) -> Result<PathBuf> {
        resolve_root(&self.connection, game, RootKind::Content).map_err(|error| {
            coded(
                ErrorCode::ProfileDrift,
                format!(
                    "PROFILE_DRIFT: the content folder of this game is not in its recorded place; put it back first: {error:#}"
                ),
            )
        })
    }

    fn files_in_game(
        &self,
        game: &Path,
        package: &str,
    ) -> Result<Vec<(RootKind, RestoreCandidate)>> {
        let game_text = game.to_string_lossy();
        let known: bool = self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM managed_packages WHERE game_path=?1 AND id=?2)",
            params![game_text.as_ref(), package],
            |row| row.get(0),
        )?;
        if !known {
            return Err(coded(
                ErrorCode::PackageNotFound,
                format!("package {package:?} is not managed for {}", game.display()),
            ));
        }
        let mut statement = self.connection.prepare(
            "SELECT root, relative_path, archive_entry, blake3, bytes
             FROM managed_files WHERE game_path=?1 AND package_id=?2
             ORDER BY root, relative_path",
        )?;
        let rows = statement
            .query_map(params![game_text.as_ref(), package], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    RestoreCandidate {
                        package_id: package.to_owned(),
                        destination: row.get(1)?,
                        archive_entry: row.get(2)?,
                        blake3: row.get(3)?,
                        bytes: row.get::<_, i64>(4)? as u64,
                    },
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.into_iter()
            .map(|(root, file)| Ok((parse_root_kind(&root)?, file)))
            .collect()
    }
}

fn check_changed(prepared: &PreparedMaterialize, expected: Option<usize>) -> Result<()> {
    let changed = prepared
        .entries
        .iter()
        .filter(|entry| entry.change.action == ToggleAction::Replace)
        .count();
    match expected {
        Some(expected) if expected != changed => Err(coded(
            ErrorCode::ProfileDrift,
            format!(
                "PROFILE_DRIFT: {changed} file(s) changed after Modn wrote them, not {expected}; look at the changes again with --dry-run"
            ),
        )),
        _ => Ok(()),
    }
}

fn on_disk(target: &Path, recorded: &str) -> Result<OnDisk> {
    let metadata = match fs::symlink_metadata(target) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(OnDisk::Missing),
        Err(error) => return Err(error.into()),
    };
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err(coded(
            ErrorCode::ProfileDrift,
            format!(
                "PROFILE_DRIFT: a link or a directory is in the place of a managed file; move it away: {}",
                target.display()
            ),
        ));
    }
    let blake3 = digest(target)?;
    Ok(if blake3 == recorded {
        OnDisk::Intact
    } else {
        OnDisk::Changed {
            blake3,
            bytes: metadata.len(),
        }
    })
}

fn report(package: &str, prepared: &PreparedMaterialize) -> PackageRepair {
    PackageRepair {
        package: package.to_owned(),
        changes: prepared
            .entries
            .iter()
            .map(|entry| entry.change.clone())
            .collect(),
    }
}
