//! Generated deploy files and pending deploy records of the state database.
//!
//! Generated files are reported, never claimed: they never enter
//! `managed_files`, so uninstall, conflicts and profile switching ignore them.

use super::Store;
use crate::transactions::ownership_key;
use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Required columns of the deploy tables, for layout validation.
pub(super) const REQUIRED_COLUMNS: [(&str, &[&str]); 2] = [
    (
        "generated_files",
        &[
            "game_path",
            "root",
            "path_key",
            "relative_path",
            "deploy_id",
            "blake3",
            "bytes",
        ],
    ),
    (
        "pending_deploys",
        &["transaction_id", "snapshot", "tool", "args", "outputs"],
    ),
];

/// One file that a committed deploy produced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct GeneratedFileRecord {
    pub(crate) root: String,
    pub(crate) relative_path: String,
    pub(crate) deploy_id: String,
    pub(crate) blake3: String,
    pub(crate) bytes: u64,
}

/// The snapshot and command of a deploy that has not committed yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PendingDeployRecord {
    pub(crate) transaction_id: String,
    pub(crate) snapshot: String,
    pub(crate) tool: String,
    pub(crate) args: Vec<String>,
    pub(crate) outputs: Vec<String>,
}

pub(crate) fn list_generated_files(
    connection: &Connection,
    installation: &Path,
) -> Result<Vec<GeneratedFileRecord>> {
    let mut statement = connection.prepare(
        "SELECT root, relative_path, deploy_id, blake3, bytes
         FROM generated_files WHERE game_path=?1 ORDER BY root, path_key",
    )?;
    let records = statement
        .query_map([installation.to_string_lossy().as_ref()], |row| {
            Ok(GeneratedFileRecord {
                root: row.get(0)?,
                relative_path: row.get(1)?,
                deploy_id: row.get(2)?,
                blake3: row.get(3)?,
                bytes: row.get::<_, i64>(4)? as u64,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(records)
}

pub(crate) fn replace_generated_files(
    connection: &Connection,
    installation: &Path,
    records: &[GeneratedFileRecord],
) -> Result<()> {
    let game_path = installation.to_string_lossy();
    connection.execute(
        "DELETE FROM generated_files WHERE game_path=?1",
        [game_path.as_ref()],
    )?;
    for record in records {
        connection.execute(
            "INSERT INTO generated_files
             (game_path, root, path_key, relative_path, deploy_id, blake3, bytes)
             VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![
                game_path.as_ref(),
                record.root,
                ownership_key(&record.relative_path),
                record.relative_path,
                record.deploy_id,
                record.blake3,
                record.bytes
            ],
        )?;
    }
    Ok(())
}

pub(crate) fn insert_pending_deploy(
    connection: &Connection,
    record: &PendingDeployRecord,
) -> Result<()> {
    connection.execute(
        "INSERT INTO pending_deploys(transaction_id, snapshot, tool, args, outputs)
         VALUES (?1,?2,?3,?4,?5)",
        params![
            record.transaction_id,
            record.snapshot,
            record.tool,
            serde_json::to_string(&record.args)?,
            serde_json::to_string(&record.outputs)?
        ],
    )?;
    Ok(())
}

pub(crate) fn read_pending_deploy(
    connection: &Connection,
    transaction_id: &str,
) -> Result<Option<PendingDeployRecord>> {
    let row = connection
        .query_row(
            "SELECT transaction_id, snapshot, tool, args, outputs
             FROM pending_deploys WHERE transaction_id=?1",
            [transaction_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                ))
            },
        )
        .optional()?;
    row.map(|(transaction_id, snapshot, tool, args, outputs)| {
        Ok(PendingDeployRecord {
            transaction_id,
            snapshot,
            tool,
            args: serde_json::from_str(&args)
                .context("stored pending deploy has invalid arguments")?,
            outputs: serde_json::from_str(&outputs)
                .context("stored pending deploy has invalid outputs")?,
        })
    })
    .transpose()
}

pub(crate) fn delete_pending_deploy(connection: &Connection, transaction_id: &str) -> Result<()> {
    connection.execute(
        "DELETE FROM pending_deploys WHERE transaction_id=?1",
        [transaction_id],
    )?;
    Ok(())
}

pub(crate) fn list_managed_keys(
    connection: &Connection,
    installation: &Path,
) -> Result<Vec<(String, String)>> {
    let mut statement = connection.prepare(
        "SELECT root, path_key FROM managed_files WHERE game_path=?1 ORDER BY root, path_key",
    )?;
    let keys = statement
        .query_map([installation.to_string_lossy().as_ref()], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(keys)
}

impl Store {
    pub(crate) fn generated_files(&self, installation: &Path) -> Result<Vec<GeneratedFileRecord>> {
        list_generated_files(&self.connection, installation)
    }

    pub(crate) fn replace_generated_files(
        &self,
        installation: &Path,
        records: &[GeneratedFileRecord],
    ) -> Result<()> {
        let transaction = self.connection.unchecked_transaction()?;
        replace_generated_files(&transaction, installation, records)?;
        transaction.commit()?;
        Ok(())
    }

    pub(crate) fn insert_pending_deploy(&self, record: &PendingDeployRecord) -> Result<()> {
        insert_pending_deploy(&self.connection, record)
    }

    pub(crate) fn read_pending_deploy(
        &self,
        transaction_id: &str,
    ) -> Result<Option<PendingDeployRecord>> {
        read_pending_deploy(&self.connection, transaction_id)
    }

    pub(crate) fn delete_pending_deploy(&self, transaction_id: &str) -> Result<()> {
        delete_pending_deploy(&self.connection, transaction_id)
    }

    pub(crate) fn managed_file_keys(&self, installation: &Path) -> Result<Vec<(String, String)>> {
        list_managed_keys(&self.connection, installation)
    }
}
