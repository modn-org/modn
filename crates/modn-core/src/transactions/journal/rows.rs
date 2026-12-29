use super::{
    parse_root_kind, Journal, JournalAction, JournalDirectory, JournalFile, JournalStatus,
};
use crate::state::{RootKind, Store};
use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};

pub(crate) struct NewJournal<'a> {
    pub(crate) id: &'a str,
    pub(crate) action: JournalAction,
    pub(crate) status: JournalStatus,
    pub(crate) game: &'a Path,
    pub(crate) package_id: &'a str,
    pub(crate) archive_blake3: Option<&'a str>,
}

pub(in crate::transactions) struct ReplacedFile<'a> {
    pub(in crate::transactions) ordinal: usize,
    pub(in crate::transactions) root: RootKind,
    pub(in crate::transactions) destination: &'a str,
    pub(in crate::transactions) package_id: &'a str,
    pub(in crate::transactions) blake3: &'a str,
    pub(in crate::transactions) bytes: u64,
}

pub(crate) fn open(connection: &Connection, journal: &NewJournal<'_>) -> Result<()> {
    connection.execute(
        "INSERT INTO pending_transactions(id,action,status,game_path,package_id,archive_blake3)
         VALUES (?1,?2,?3,?4,?5,?6)",
        params![
            journal.id,
            journal.action.label(),
            journal.status.label(),
            journal.game.to_string_lossy().as_ref(),
            journal.package_id,
            journal.archive_blake3
        ],
    )?;
    Ok(())
}

pub(in crate::transactions) fn record_files(
    connection: &Connection,
    id: &str,
    files: &[JournalFile],
) -> Result<()> {
    for file in files {
        connection.execute(
            "INSERT INTO pending_files(transaction_id,ord,root,relative_path,blake3,bytes)
             VALUES (?1,?2,?3,?4,?5,?6)",
            params![
                id,
                file.ordinal as i64,
                file.root.label(),
                file.destination,
                file.blake3,
                file.bytes as i64
            ],
        )?;
    }
    Ok(())
}

pub(in crate::transactions) fn record_replaced(
    connection: &Connection,
    id: &str,
    file: &ReplacedFile<'_>,
) -> Result<()> {
    connection.execute(
        "INSERT INTO pending_overrides
         (transaction_id,ord,root,relative_path,package_id,blake3,bytes)
         VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![
            id,
            file.ordinal as i64,
            file.root.label(),
            file.destination,
            file.package_id,
            file.blake3,
            file.bytes as i64
        ],
    )?;
    Ok(())
}

pub(in crate::transactions) fn mark_committed(
    connection: &Connection,
    id: &str,
    operation: &str,
) -> Result<()> {
    let committed = connection.execute(
        "UPDATE pending_transactions SET status='committed' WHERE id=?1 AND status='pending'",
        [id],
    )?;
    if committed != 1 {
        bail!("{operation} journal {id} is no longer pending; run 'modn recover'");
    }
    Ok(())
}

pub(crate) fn close(connection: &Connection, id: &str) -> Result<()> {
    for statement in [
        "DELETE FROM pending_deploys WHERE transaction_id=?1",
        "DELETE FROM pending_directories WHERE transaction_id=?1",
        "DELETE FROM pending_created_directories WHERE transaction_id=?1",
        "DELETE FROM pending_links WHERE transaction_id=?1",
        "DELETE FROM link_recorded_journals WHERE transaction_id=?1",
        "DELETE FROM pending_overrides WHERE transaction_id=?1",
        "DELETE FROM pending_restores WHERE transaction_id=?1",
        "DELETE FROM pending_profile_switches WHERE transaction_id=?1",
        "DELETE FROM pending_files WHERE transaction_id=?1",
        "DELETE FROM pending_transactions WHERE id=?1",
    ] {
        connection.execute(statement, [id])?;
    }
    Ok(())
}

impl Store {
    #[expect(
        clippy::too_many_arguments,
        reason = "journal keeps file and directory witnesses separately"
    )]
    pub(in crate::transactions) fn insert_journal(
        &mut self,
        id: &str,
        action: JournalAction,
        game: &Path,
        package_id: &str,
        archive_blake3: Option<&str>,
        files: &[JournalFile],
        directories: &[String],
    ) -> Result<()> {
        let tx = self.connection.transaction()?;
        open(
            &tx,
            &NewJournal {
                id,
                action,
                status: JournalStatus::Pending,
                game,
                package_id,
                archive_blake3,
            },
        )?;
        record_files(&tx, id, files)?;
        for (ordinal, directory) in directories.iter().enumerate() {
            let identity: Option<String> = if matches!(
                action,
                JournalAction::Uninstall | JournalAction::Cleanup
            ) {
                Some(tx.query_row(
                    "SELECT identity FROM managed_directories WHERE package_id=?1 AND root=?2 AND relative_path=?3",
                    params![package_id, RootKind::Game.label(), directory],
                    |row| row.get::<_, Option<String>>(0),
                )?.context("owned directory identity missing")?)
            } else {
                None
            };
            tx.execute(
                "INSERT INTO pending_directories(transaction_id,ord,root,relative_path,identity) VALUES (?1,?2,?3,?4,?5)",
                params![id, ordinal as i64, RootKind::Game.label(), directory, identity])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub(in crate::transactions) fn begin_staging(
        &mut self,
        id: &str,
        game: &Path,
        hash: &str,
        allowed: Option<&str>,
    ) -> Result<()> {
        self.ensure_pending_only(allowed)?;
        let tx = self.connection.transaction()?;
        open(
            &tx,
            &NewJournal {
                id,
                action: JournalAction::Install,
                status: JournalStatus::Staging,
                game,
                package_id: id,
                archive_blake3: Some(hash),
            },
        )?;
        tx.execute(
            "INSERT INTO link_recorded_journals(transaction_id) VALUES (?1)",
            [id],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub(in crate::transactions) fn stage_ready(
        &mut self,
        id: &str,
        files: &[JournalFile],
        directories: &[JournalDirectory],
    ) -> Result<()> {
        let tx = self.connection.transaction()?;
        record_files(&tx, id, files)?;
        for (index, directory) in directories.iter().enumerate() {
            tx.execute(
                "INSERT INTO pending_directories(transaction_id,ord,root,relative_path) VALUES (?1,?2,?3,?4)",
                params![id, index as i64, directory.root.label(), directory.path])?;
        }
        tx.execute(
            "UPDATE pending_transactions SET status='pending' WHERE id=?1 AND status='staging'",
            [id],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub(in crate::transactions) fn record_directory_identity(
        &mut self,
        journal_id: &str,
        kind: RootKind,
        root: &str,
        identity: &str,
    ) -> Result<()> {
        let updated = self.connection.execute(
            "UPDATE pending_directories SET identity=?4
             WHERE transaction_id=?1 AND root=?2 AND relative_path=?3 AND identity IS NULL",
            params![journal_id, kind.label(), root, identity],
        )?;
        if updated != 1 {
            bail!("cannot persist exclusive directory identity: {root}");
        }
        Ok(())
    }

    pub(in crate::transactions) fn pending(&self) -> Result<Vec<Journal>> {
        let mut statement = self.connection.prepare(
            "SELECT id, action, status, game_path FROM pending_transactions
             ORDER BY action = 'uninstall', id",
        )?;
        let entries = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut journals = Vec::with_capacity(entries.len());
        for (id, action, status, game) in entries {
            let mut statement = self.connection.prepare(
                "SELECT ord, root, relative_path, blake3, bytes FROM pending_files
                 WHERE transaction_id=?1 ORDER BY ord",
            )?;
            let rows = statement
                .query_map([&id], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, i64>(4)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            drop(statement);
            let mut files = Vec::with_capacity(rows.len());
            for (ordinal, root, destination, blake3, bytes) in rows {
                files.push(JournalFile {
                    ordinal: ordinal as usize,
                    root: parse_root_kind(&root)?,
                    destination,
                    archive_entry: String::new(),
                    blake3,
                    bytes: bytes as u64,
                });
            }
            let mut statement = self.connection.prepare(
                "SELECT root,relative_path,identity FROM pending_directories
                 WHERE transaction_id=?1 ORDER BY ord",
            )?;
            let rows = statement
                .query_map([&id], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<String>>(2)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            drop(statement);
            let mut directories = Vec::with_capacity(rows.len());
            for (root, path, identity) in rows {
                directories.push(JournalDirectory {
                    root: parse_root_kind(&root)?,
                    path,
                    identity,
                });
            }
            journals.push(Journal {
                id,
                action,
                status,
                game: PathBuf::from(game),
                files,
                directories,
            });
        }
        Ok(journals)
    }
}

#[cfg(test)]
#[path = "rows_tests.rs"]
mod tests;
