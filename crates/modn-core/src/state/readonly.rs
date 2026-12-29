use super::schema;
use anyhow::Result;
use rusqlite::{ffi, Connection, OpenFlags};
use std::path::Path;

pub(super) fn open(path: &Path) -> Result<Connection> {
    let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    match schema::version(&connection) {
        Err(error) if has_interrupted_commit(&error) => {
            drop(connection);
            roll_back_interrupted_commit(path)?;
            Ok(Connection::open_with_flags(
                path,
                OpenFlags::SQLITE_OPEN_READ_ONLY,
            )?)
        }
        _ => Ok(connection),
    }
}

fn has_interrupted_commit(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<rusqlite::Error>()
        .and_then(rusqlite::Error::sqlite_error)
        .is_some_and(|error| error.extended_code == ffi::SQLITE_READONLY_ROLLBACK)
}

fn roll_back_interrupted_commit(path: &Path) -> Result<()> {
    let writable = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    schema::version(&writable).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Store;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn a_read_only_open_rolls_back_an_interrupted_commit() {
        let temp = tempdir().expect("fixture");
        let db = temp.path().join("state.sqlite");
        drop(Store::open(&db).expect("state"));
        let writer = Connection::open(&db).expect("database");
        writer
            .execute_batch(
                "PRAGMA cache_size = 1;
                 BEGIN IMMEDIATE;
                 CREATE TABLE unfinished(bytes BLOB);
                 WITH RECURSIVE numbers(n) AS (
                     SELECT 1 UNION ALL SELECT n + 1 FROM numbers WHERE n < 200)
                 INSERT INTO unfinished SELECT zeroblob(4000) FROM numbers;",
            )
            .expect("written pages");
        let stopped = tempdir().expect("copy");
        for name in ["state.sqlite", "state.sqlite-journal", ".schema.lock"] {
            fs::copy(temp.path().join(name), stopped.path().join(name)).expect("copied file");
        }
        let db = stopped.path().join("state.sqlite");
        let raw = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .expect("read-only database");
        assert!(has_interrupted_commit(
            &schema::version(&raw).expect_err("interrupted commit")
        ));
        drop(raw);

        let store = Store::open_readonly(&db).expect("read-only state");

        assert!(store.list().expect("installations").is_empty());
        let unfinished: bool = store
            .connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='unfinished')",
                [],
                |row| row.get(0),
            )
            .expect("tables");
        assert!(!unfinished);
    }
}
