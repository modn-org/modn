use super::{ddl, schema};
use crate::error::{coded, ErrorCode};
use anyhow::{anyhow, Context, Result};
use rusqlite::backup::Backup;
use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub(super) const FROM: i64 = 10;
const TO: i64 = 11;
const _: () = assert!(TO == super::roots::SCHEMA_VERSION);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    BackedUp,
    Changed,
}

pub(super) fn is_needed(connection: &Connection) -> Result<bool> {
    Ok(schema::version(connection)? == FROM)
}

pub(super) fn has_unfinished(connection: &Connection) -> Result<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM pending_transactions)
             OR EXISTS(SELECT 1 FROM pending_stacks)",
        [],
        |row| row.get(0),
    )?)
}

pub(super) fn database(connection: &mut Connection, path: &Path) -> Result<()> {
    run(connection, path, &mut |_| Ok(()))
}

pub(super) fn in_memory(source: &Connection, path: &Path) -> Result<Connection> {
    schema::validate_layout(source, path, FROM)?;
    let mut copy = copy_to_memory(source)?;
    let tx = copy.transaction()?;
    change(&tx)?;
    tx.commit()?;
    copy.pragma_update(None, "query_only", true)?;
    Ok(copy)
}

fn run(
    connection: &mut Connection,
    path: &Path,
    after: &mut dyn FnMut(Step) -> Result<()>,
) -> Result<()> {
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    schema::validate_layout(&tx, path, FROM)?;
    if has_unfinished(&tx)? {
        return Err(coded(
            ErrorCode::PendingTransaction,
            format!(
                "state database {} uses schema version {FROM} and has an unfinished transaction; run 'modn recover' before another write. Modn did not change the database.",
                path.display()
            ),
        ));
    }
    let backup = back_up(path)?;
    let changed = after(Step::BackedUp)
        .and_then(|()| change(&tx))
        .and_then(|()| schema::validate_layout(&tx, path, TO))
        .and_then(|()| after(Step::Changed));
    if let Err(error) = changed {
        drop(tx);
        let kept = match fs::remove_file(&backup) {
            Ok(()) => String::new(),
            Err(_) => format!(" An unused backup stays at {}.", backup.display()),
        };
        return Err(error.context(format!(
            "cannot change state database {} from schema version {FROM} to {TO}. The database is unchanged.{kept}",
            path.display()
        )));
    }
    tx.commit().with_context(|| {
        format!(
            "cannot finish the change of state database {} from schema version {FROM} to {TO}. Close other programs that use this file and run the command again. A backup of the schema {FROM} database stays at {}",
            path.display(),
            backup.display()
        )
    })
}

fn change(connection: &Connection) -> Result<()> {
    connection.execute_batch(ddl::PROVIDER_PROVENANCE)?;
    connection.execute_batch(ddl::SETTINGS_FOLDERS)?;
    connection.pragma_update(None, "user_version", TO)?;
    Ok(())
}

fn back_up(path: &Path) -> Result<PathBuf> {
    write_backup(path).with_context(|| format!("cannot back up state database {}", path.display()))
}

fn write_backup(path: &Path) -> Result<PathBuf> {
    let directory = path.parent().context("missing state parent")?;
    let mut partial = tempfile::Builder::new()
        .prefix(".state-backup-")
        .tempfile_in(directory)?
        .into_temp_path();
    let source = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut target = Connection::open(&partial)?;
    copy_pages(&source, &mut target)?;
    target.close().map_err(|(_, error)| error)?;
    OpenOptions::new().write(true).open(&partial)?.sync_all()?;
    for number in 1..=1000 {
        let backup = backup_path(path, number)?;
        match partial.persist_noclobber(&backup) {
            Ok(()) => return Ok(backup),
            Err(failed) if failed.error.kind() == std::io::ErrorKind::AlreadyExists => {
                partial = failed.path;
            }
            Err(failed) => return Err(failed.error.into()),
        }
    }
    Err(anyhow!("too many backups exist; move them aside"))
}

fn backup_path(path: &Path, number: u32) -> Result<PathBuf> {
    let mut name = OsString::from(path.file_name().context("missing state file name")?);
    name.push(format!(".schema-{FROM}"));
    if number > 1 {
        name.push(format!(".{number}"));
    }
    name.push(".backup");
    Ok(path.with_file_name(name))
}

pub(super) fn copy_to_memory(source: &Connection) -> Result<Connection> {
    let mut copy = Connection::open_in_memory()?;
    copy_pages(source, &mut copy)?;
    Ok(copy)
}

fn copy_pages(source: &Connection, target: &mut Connection) -> Result<()> {
    Backup::new(source, target)?.run_to_completion(i32::MAX, Duration::from_millis(50), None)?;
    Ok(())
}

#[cfg(test)]
mod tests;
