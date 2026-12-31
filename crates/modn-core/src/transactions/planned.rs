use super::update::{vacate, Replacement};
use super::validation::validate_directory_reservations;
use super::{ownership_key, Standing};
use crate::planning::{insert_destination, InstallPlan};
use crate::profile_priority::active_path_claims;
use crate::state::profiles::{append_package, ensure_profile, transfer_memberships};
use crate::state::{RootKind, Store};
use anyhow::{bail, Result};
use rusqlite::{params, Transaction};
use std::collections::BTreeSet;

pub(super) const NOT_WRITTEN: &str = "";

const REMOVED_TABLE: &str = "planned_removals";

pub(super) fn removed(store: &Store) -> Result<BTreeSet<String>> {
    let planned: bool = store.connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM temp.sqlite_master WHERE name=?1)",
        [REMOVED_TABLE],
        |row| row.get(0),
    )?;
    if !planned {
        return Ok(BTreeSet::new());
    }
    let mut query = store
        .connection
        .prepare(&format!("SELECT path_key FROM temp.{REMOVED_TABLE}"))?;
    let keys = query
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(keys)
}

struct File<'a> {
    root: &'a str,
    destination: &'a str,
    entry: &'a str,
    blake3: &'a str,
    bytes: i64,
}

fn own(tx: &Transaction<'_>, game: &str, package: &str, file: &File<'_>) -> Result<()> {
    tx.execute(
        "INSERT OR REPLACE INTO managed_files
         (game_path,root,path_key,relative_path,package_id,blake3,bytes,archive_entry)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
        params![
            game,
            file.root,
            ownership_key(file.destination),
            file.destination,
            package,
            file.blake3,
            file.bytes,
            file.entry
        ],
    )?;
    Ok(())
}

fn leave(tx: &Transaction<'_>, game: &str, package: &str) -> Result<()> {
    let won: Vec<(String, String)> = tx
        .prepare("SELECT root, path_key FROM managed_files WHERE package_id=?1")?
        .query_map([package], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    vacate(
        tx,
        Replacement {
            package_id: package,
            journal_id: package,
        },
    )?;
    tx.execute_batch(&format!(
        "CREATE TEMP TABLE IF NOT EXISTS {REMOVED_TABLE}(path_key TEXT PRIMARY KEY)"
    ))?;
    for (root, key) in won {
        if let Some(next) = active_path_claims(tx, game, &root, &key)?.first() {
            let file = File {
                root: &next.root,
                destination: &next.relative_path,
                entry: &next.archive_entry,
                blake3: NOT_WRITTEN,
                bytes: next.bytes.try_into()?,
            };
            own(tx, game, &next.package_id, &file)?;
        } else if root == RootKind::Game.label() {
            tx.execute(
                &format!("INSERT OR IGNORE INTO temp.{REMOVED_TABLE} VALUES (?1)"),
                [key],
            )?;
        }
    }
    Ok(())
}

impl Store {
    pub(crate) fn fits_planned(&self, plan: &InstallPlan, replaced: Option<&str>) -> Result<()> {
        let game = &plan.game_installation;
        let mut targets: BTreeSet<String> = self
            .connection
            .prepare(
                "SELECT root || ':' || path_key FROM managed_files WHERE game_path=?1 AND blake3=?2",
            )?
            .query_map(params![game.to_string_lossy(), NOT_WRITTEN], |row| {
                row.get(0)
            })?
            .collect::<rusqlite::Result<_>>()?;
        for file in &plan.operations {
            let code = insert_destination(&mut targets, &file.root, &file.destination);
            if code == Some("FILE_DIRECTORY_COLLISION") {
                bail!(
                    "{} cannot be a file and a folder at the same time",
                    file.destination
                );
            }
        }
        let folders: BTreeSet<String> = plan
            .operations
            .iter()
            .filter_map(|file| file.owned_directory.clone())
            .collect();
        validate_directory_reservations(self, game, &Vec::from_iter(folders), replaced)
    }

    pub(crate) fn package_name(&self, package_id: &str) -> Result<Option<String>> {
        Ok(match super::catalog::reference_of(self, package_id)? {
            Some(reference) => Some(reference.to_string()),
            None => self
                .provider_provenance(package_id)?
                .map(|origin| origin.package)
                .or(
                    crate::history::package_metadata(&self.connection, package_id)?
                        .map(|recorded| recorded.mod_id)
                        .filter(|name| name != package_id),
                ),
        })
    }

    pub(crate) fn record_planned(
        &self,
        plan: &InstallPlan,
        package: &str,
        replaced: Option<&str>,
    ) -> Result<()> {
        let game = plan.game_installation.to_string_lossy();
        let standing = replaced
            .map(|old| Standing::of(self, &plan.game_installation, old))
            .transpose()?;
        let tx = self.connection.unchecked_transaction()?;
        let profile = ensure_profile(&tx, &plan.game_installation)?;
        tx.execute(
            "INSERT INTO managed_packages(id,game_path,archive_blake3) VALUES (?1,?2,?3)",
            params![package, game, plan.archive_blake3],
        )?;
        let moved = match replaced {
            Some(old) => {
                leave(&tx, &game, old)?;
                transfer_memberships(&tx, old, package)?
            }
            None => 0,
        };
        if moved == 0 {
            append_package(&tx, &profile.id, package)?;
        }
        for operation in &plan.operations {
            let file = File {
                root: &operation.root,
                destination: &operation.destination,
                entry: &operation.source,
                blake3: NOT_WRITTEN,
                bytes: operation.bytes.try_into()?,
            };
            if standing
                .as_ref()
                .is_none_or(|standing| standing.writes(file.root, file.destination))
            {
                own(&tx, &game, package, &file)?;
            }
            tx.execute(
                "INSERT OR IGNORE INTO file_claims
                 (package_id,game_path,root,path_key,relative_path,archive_entry,blake3,bytes)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
                params![
                    package,
                    game,
                    file.root,
                    ownership_key(file.destination),
                    file.destination,
                    file.entry,
                    file.blake3,
                    file.bytes
                ],
            )?;
        }
        let folders: BTreeSet<(&str, &str)> = plan
            .operations
            .iter()
            .filter_map(|file| Some((file.root.as_str(), file.owned_directory.as_deref()?)))
            .collect();
        for (root, folder) in folders {
            tx.execute(
                "INSERT OR IGNORE INTO managed_directories
                 (game_path,root,path_key,relative_path,package_id,identity)
                 VALUES (?1,?2,?3,?4,?5,?6)",
                params![
                    game,
                    root,
                    ownership_key(folder),
                    folder,
                    package,
                    NOT_WRITTEN
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}
