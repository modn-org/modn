use super::super::journal::digest;
use crate::error::{coded, ErrorCode};
use crate::state::Store;
use anyhow::Result;
use rusqlite::{params, Connection};
use std::fs;
use std::path::Path;

pub(in crate::transactions) fn require_current(target: &Path, expected: &str) -> Result<()> {
    match fs::symlink_metadata(target) {
        Ok(metadata)
            if metadata.is_file()
                && !metadata.file_type().is_symlink()
                && digest(target)? == expected =>
        {
            Ok(())
        }
        Ok(_) => Err(drift(target)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Err(drift(target)),
        Err(error) => Err(error.into()),
    }
}

pub(in crate::transactions) fn require_absent(target: &Path) -> Result<()> {
    match fs::symlink_metadata(target) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Ok(_) => Err(coded(
            ErrorCode::ProfileDrift,
            format!(
                "PROFILE_DRIFT: an unmanaged file occupies {}; move it away, then run 'modn doctor'",
                target.display()
            ),
        )),
        Err(error) => Err(error.into()),
    }
}

fn drift(target: &Path) -> anyhow::Error {
    coded(
        ErrorCode::ProfileDrift,
        format!(
            "PROFILE_DRIFT: managed file changed on disk; run 'modn doctor': {}",
            target.display()
        ),
    )
}

pub(in crate::transactions) fn profile_priority(
    store: &Store,
    profile_id: &str,
    package: &str,
) -> Result<i64> {
    Ok(store.connection.query_row(
        "SELECT priority FROM profile_packages WHERE profile_id=?1 AND package_id=?2",
        params![profile_id, package],
        |row| row.get(0),
    )?)
}

pub(crate) fn member_order(connection: &Connection, profile_id: &str) -> Result<Vec<String>> {
    let mut statement = connection.prepare(
        "SELECT package_id FROM profile_packages
         WHERE profile_id=?1 ORDER BY priority DESC",
    )?;
    let members = statement
        .query_map([profile_id], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(members)
}

pub(in crate::transactions) fn active_profile_id(store: &Store, game: &Path) -> Result<String> {
    Ok(store.connection.query_row(
        "SELECT id FROM profiles WHERE game_path=?1 AND active=1",
        [game.to_string_lossy().as_ref()],
        |row| row.get(0),
    )?)
}
