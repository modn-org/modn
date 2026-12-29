use super::{profiles, roots};
use anyhow::Result;
use rusqlite::Connection;
use std::path::Path;

pub(super) fn version(connection: &Connection) -> Result<i64> {
    Ok(connection.pragma_query_value(None, "user_version", |row| row.get(0))?)
}

pub(super) fn validate_package_schema(connection: &Connection, path: &Path) -> Result<()> {
    validate_layout(connection, path, required_schema_version())
}

pub(super) fn validate_layout(connection: &Connection, path: &Path, expected: i64) -> Result<()> {
    let version = version(connection)?;
    if version != expected {
        return Err(schema_refusal(path, version, ""));
    }
    let (archive_required, manual_origin, file_digest, pending_digest, retired_digest): (
        Option<i64>,
        bool,
        Option<i64>,
        Option<i64>,
        bool,
    ) = connection.query_row(
        r#"SELECT
            (SELECT "notnull" FROM pragma_table_info('managed_packages')
             WHERE name='archive_blake3'),
            EXISTS(SELECT 1 FROM pragma_table_info('managed_packages') WHERE name='origin'),
            (SELECT "notnull" FROM pragma_table_info('managed_files') WHERE name='blake3'),
            (SELECT "notnull" FROM pragma_table_info('pending_files') WHERE name='blake3'),
            EXISTS(SELECT 1 FROM pragma_table_info('managed_files') WHERE name='sha256')
                OR EXISTS(SELECT 1 FROM pragma_table_info('pending_files') WHERE name='sha256')"#,
        [],
        |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            ))
        },
    )?;
    if archive_required != Some(1)
        || manual_origin
        || file_digest != Some(1)
        || pending_digest != Some(1)
        || retired_digest
    {
        return Err(layout_refusal(path, version));
    }
    for table in profiles::TABLES {
        let present: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
            [table],
            |row| row.get(0),
        )?;
        if !present {
            return Err(layout_refusal(path, version));
        }
    }
    let (profile_column, archive_entry_column): (Option<i64>, Option<i64>) = connection.query_row(
        r#"SELECT
            (SELECT "notnull" FROM pragma_table_info('managed_files') WHERE name='profile_id'),
            (SELECT "notnull" FROM pragma_table_info('managed_files') WHERE name='archive_entry')"#,
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if profile_column != Some(1) || archive_entry_column != Some(1) {
        return Err(layout_refusal(path, version));
    }
    for (table, columns, since) in REQUIRED_COLUMNS {
        if version < since {
            continue;
        }
        let present: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
            [table],
            |row| row.get(0),
        )?;
        if !present {
            return Err(layout_refusal(path, version));
        }
        for &column in columns {
            let present: bool = connection.query_row(
                &format!("SELECT EXISTS(SELECT 1 FROM pragma_table_info('{table}') WHERE name=?1)"),
                [column],
                |row| row.get(0),
            )?;
            if !present {
                return Err(layout_refusal(path, version));
            }
        }
    }
    Ok(())
}

const REQUIRED_COLUMNS: [(&str, &[&str], i64); 4] = [
    (
        "nexus_provenance",
        &[
            "package_id",
            "game_domain",
            "mod_id",
            "file_id",
            "file_name",
            "upstream_name",
            "upstream_version",
        ],
        10,
    ),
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
        10,
    ),
    (
        "pending_deploys",
        &["transaction_id", "snapshot", "tool", "args", "outputs"],
        10,
    ),
    (
        "provider_provenance",
        &["package_id", "provider", "package", "version"],
        11,
    ),
];

fn layout_refusal(path: &Path, version: i64) -> anyhow::Error {
    schema_refusal(
        path,
        version,
        "It does not use the table layout this build writes.",
    )
}

fn required_schema_version() -> i64 {
    roots::SCHEMA_VERSION.max(crate::approval::SCHEMA_VERSION)
}

fn schema_refusal(path: &Path, found: i64, detail: &str) -> anyhow::Error {
    crate::error::coded(
        crate::error::ErrorCode::StateSchemaMismatch,
        format!(
            "state database {} has schema version {found}, but this Modn build needs schema version {}. {detail} Modn did not read or change the database. If a transaction was still pending in that state, run `modn recover` with the earlier Modn build first. Move it aside to start a new state; files Modn installed stay on disk but are no longer tracked.",
            path.display(),
            required_schema_version()
        ),
    )
}
