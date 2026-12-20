use super::super::created_dirs;
use super::super::ownership_key;
use super::super::restore::{self, PendingRestore};
use super::plan::active_profile_id;
use super::types::WriteBack;
use crate::state::Store;
use anyhow::{bail, Context, Result};
use rusqlite::params;
use std::collections::BTreeMap;
use std::path::PathBuf;

pub(in crate::transactions) struct CommitFile {
    pub(in crate::transactions) ordinal: usize,
    pub(in crate::transactions) root: String,
    pub(in crate::transactions) path_key: String,
    pub(in crate::transactions) relative_path: String,
    pub(in crate::transactions) game_path: String,
    pub(in crate::transactions) blake3: String,
}

impl Store {
    fn journal_files(&self, id: &str) -> Result<Vec<CommitFile>> {
        let mut statement = self.connection.prepare(
            "SELECT file.ord, file.root, file.relative_path, journal.game_path, file.blake3
             FROM pending_files file
             JOIN pending_transactions journal ON journal.id = file.transaction_id
             WHERE file.transaction_id=?1 ORDER BY file.ord",
        )?;
        let rows = statement
            .query_map([id], |row| {
                let destination: String = row.get(2)?;
                Ok(CommitFile {
                    ordinal: row.get::<_, i64>(0)? as usize,
                    root: row.get(1)?,
                    path_key: ownership_key(&destination),
                    relative_path: destination,
                    game_path: row.get(3)?,
                    blake3: row.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
}

pub(in crate::transactions) fn commit_materialize(
    store: &mut Store,
    id: &str,
    write_back: &WriteBack,
) -> Result<()> {
    let label = write_back
        .journal_label()
        .context("profile change has no file journal")?;
    let files = store.journal_files(id)?;
    let restores = restore::pending_restores(store, id)?;
    let game = store_game(store, id)?;
    let active = active_profile_id(store, &game)?;
    let tx = store.connection.transaction()?;
    apply_winners(
        &tx,
        &files,
        &restores,
        &active,
        write_back.removing_package(),
    )?;
    write_back.apply_state(&tx)?;
    created_dirs::commit(&tx, id, &game, None)?;
    let committed = tx.execute(
        "UPDATE pending_transactions SET status='committed' WHERE id=?1 AND status='pending'",
        [id],
    )?;
    if committed != 1 {
        bail!("{label} journal {id} is no longer pending; run 'modn recover'");
    }
    tx.commit()?;
    Ok(())
}

fn is_created_entry(file: &CommitFile) -> bool {
    file.blake3.is_empty()
}

pub(in crate::transactions) fn apply_winners(
    tx: &rusqlite::Transaction<'_>,
    files: &[CommitFile],
    restores: &BTreeMap<usize, PendingRestore>,
    active: &str,
    removing: Option<&str>,
) -> Result<()> {
    for file in files {
        if let Some(restore) = restores.get(&file.ordinal) {
            if is_created_entry(file) {
                tx.execute(
                    "INSERT INTO managed_files
                     (game_path,root,path_key,relative_path,package_id,blake3,bytes,profile_id,archive_entry)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                    params![
                        file.game_path,
                        file.root,
                        file.path_key,
                        file.relative_path,
                        restore.package_id,
                        restore.blake3,
                        restore.bytes as i64,
                        active,
                        restore.archive_entry
                    ],
                )
                .with_context(|| {
                    format!(
                        "profile change created file {} already has a winner row",
                        file.relative_path
                    )
                })?;
            } else {
                let updated = tx.execute(
                    "UPDATE managed_files
                     SET package_id=?1, blake3=?2, bytes=?3, archive_entry=?4
                     WHERE game_path=?5 AND root=?6 AND path_key=?7 AND blake3=?8 AND package_id<>?1",
                    params![
                        restore.package_id,
                        restore.blake3,
                        restore.bytes as i64,
                        restore.archive_entry,
                        file.game_path,
                        file.root,
                        file.path_key,
                        file.blake3
                    ],
                )?;
                if updated != 1 {
                    bail!(
                        "profile change winner row changed for {}; run 'modn doctor'",
                        file.relative_path
                    );
                }
            }
        } else {
            let deleted = match removing {
                Some(package) => tx.execute(
                    "DELETE FROM managed_files
                     WHERE game_path=?1 AND root=?2 AND path_key=?3 AND package_id=?4",
                    params![file.game_path, file.root, file.path_key, package],
                )?,
                None => tx.execute(
                    "DELETE FROM managed_files
                     WHERE game_path=?1 AND root=?2 AND path_key=?3 AND blake3=?4",
                    params![file.game_path, file.root, file.path_key, file.blake3],
                )?,
            };
            if deleted != 1 {
                bail!(
                    "profile change winner row is missing for {}",
                    file.relative_path
                );
            }
        }
    }
    Ok(())
}

pub(crate) fn write_ranks(
    tx: &rusqlite::Transaction<'_>,
    profile_id: &str,
    order: &[String],
) -> Result<()> {
    write_ranks_with(tx, profile_id, order, "profile has too many packages")
}

pub(in crate::transactions) fn write_applied_ranks(
    tx: &rusqlite::Transaction<'_>,
    profile_id: &str,
    order: &[String],
) -> Result<()> {
    write_ranks_with(
        tx,
        profile_id,
        order,
        "profile has too many packages to rank",
    )
}

fn write_ranks_with(
    tx: &rusqlite::Transaction<'_>,
    profile_id: &str,
    order: &[String],
    overflow: &'static str,
) -> Result<()> {
    tx.execute(
        "UPDATE profile_packages SET priority=priority+1000000 WHERE profile_id=?1",
        [profile_id],
    )?;
    let count = i64::try_from(order.len()).context(overflow)?;
    for (index, member) in order.iter().enumerate() {
        let index = i64::try_from(index).context(overflow)?;
        let updated = tx.execute(
            "UPDATE profile_packages SET priority=?1
             WHERE profile_id=?2 AND package_id=?3",
            params![count - 1 - index, profile_id, member],
        )?;
        if updated != 1 {
            bail!("profile membership changed while reordering; retry");
        }
    }
    Ok(())
}

fn store_game(store: &Store, id: &str) -> Result<PathBuf> {
    let game: String = store.connection.query_row(
        "SELECT game_path FROM pending_transactions WHERE id=?1",
        [id],
        |row| row.get(0),
    )?;
    Ok(game.into())
}
