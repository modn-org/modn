use super::{run, Step};
use crate::error::{code_of, ErrorCode};
use crate::state::Store;
use rusqlite::types::Value;
use rusqlite::{Connection, OpenFlags};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::{tempdir, TempDir};

type Rows = BTreeMap<String, Vec<Vec<Value>>>;

const STOP_AT: &str = "MODN_TEST_STOP_MIGRATION_AT";
const STOP_DATABASE: &str = "MODN_TEST_STOP_MIGRATION_DATABASE";

fn schema_ten() -> (TempDir, PathBuf) {
    let temp = tempdir().expect("fixture");
    let db = temp.path().join("state.sqlite");
    let connection = Connection::open(&db).expect("database");
    connection
        .execute_batch(include_str!("schema_ten.sql"))
        .expect("schema 10 state");
    connection
        .execute(
            "UPDATE created_directories SET path_key=?1",
            [crate::transactions::directory_candidate_key("mods")],
        )
        .expect("platform key");
    drop(connection);
    fs::write(temp.path().join(".schema.lock"), b"").expect("schema lock");
    (temp, db)
}

fn read(path: &Path) -> Connection {
    Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).expect("database")
}

fn version(connection: &Connection) -> i64 {
    super::schema::version(connection).expect("version")
}

fn rows(connection: &Connection) -> Rows {
    let tables: Vec<String> = connection
        .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'")
        .expect("tables")
        .query_map([], |row| row.get(0))
        .expect("tables")
        .collect::<rusqlite::Result<_>>()
        .expect("tables");
    tables
        .into_iter()
        .map(|table| {
            let mut statement = connection
                .prepare(&format!("SELECT * FROM {table} ORDER BY rowid"))
                .expect("table");
            let columns = statement.column_count();
            let rows = statement
                .query_map([], |row| (0..columns).map(|n| row.get(n)).collect())
                .expect("rows")
                .collect::<rusqlite::Result<_>>()
                .expect("rows");
            (table, rows)
        })
        .collect()
}

fn layout(connection: &Connection) -> BTreeMap<String, Vec<(String, String, i64, i64)>> {
    rows(connection)
        .into_keys()
        .map(|table| {
            let columns = connection
                .prepare(&format!("PRAGMA table_info({table})"))
                .expect("columns")
                .query_map([], |row| {
                    Ok((row.get(1)?, row.get(2)?, row.get(3)?, row.get(5)?))
                })
                .expect("columns")
                .collect::<rusqlite::Result<_>>()
                .expect("columns");
            (table, columns)
        })
        .collect()
}

fn files(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(directory)
        .expect("state directory")
        .map(|entry| {
            let entry = entry.expect("entry");
            entry.file_name().to_string_lossy().into_owned()
        })
        .collect();
    names.sort();
    names
}

fn add_pending(db: &Path) {
    Connection::open(db)
        .expect("database")
        .execute(
            "INSERT INTO pending_transactions(id,action,status,game_path,package_id)
             VALUES ('pending','install','staged','/game','new')",
            [],
        )
        .expect("pending transaction");
}

#[test]
fn a_full_schema_ten_database_keeps_every_row() {
    let (temp, db) = schema_ten();
    let mut before = rows(&read(&db));

    let store = Store::open(&db).expect("migrated state");

    let backup = temp.path().join("state.sqlite.schema-10.backup");
    assert_eq!(version(&read(&backup)), 10);
    assert_eq!(rows(&read(&backup)), before);
    assert_eq!(version(&store.connection), 11);
    for table in ["provider_provenance", "settings_folders"] {
        assert_eq!(before.insert(table.into(), vec![]), None);
    }
    assert_eq!(rows(&store.connection), before);
    let fresh = Store::open_empty_in_memory(temp.path()).expect("fresh state");
    assert_eq!(layout(&store.connection), layout(&fresh.connection));
    drop(store);
    Store::open(&db).expect("second open");
    assert_eq!(
        files(temp.path()),
        [
            ".schema.lock",
            "state.sqlite",
            "state.sqlite.schema-10.backup"
        ]
    );
}

#[test]
fn a_read_only_open_reads_schema_ten_without_changing_it() {
    for pending in [false, true] {
        let (temp, db) = schema_ten();
        if pending {
            add_pending(&db);
        }
        let bytes = fs::read(&db).expect("bytes");
        let names = files(temp.path());

        let store = Store::open_readonly(&db).expect("read-only state");

        assert_eq!(store.list().expect("installations").len(), 1);
        assert_eq!(version(&store.connection), 11);
        store
            .connection
            .execute("DELETE FROM game_installations", [])
            .expect_err("a write to the copy");
        assert_eq!(fs::read(&db).expect("bytes"), bytes);
        assert_eq!(files(temp.path()), names);
    }
}

#[test]
fn an_unfinished_transaction_blocks_the_change_until_recovery() {
    let (temp, db) = schema_ten();
    add_pending(&db);
    let bytes = fs::read(&db).expect("bytes");
    let names = files(temp.path());

    let error = Store::open(&db).err().expect("pending transaction");

    assert_eq!(code_of(&error), Some(ErrorCode::PendingTransaction));
    assert!(format!("{error:#}").contains("modn recover"), "{error:#}");
    assert_eq!(fs::read(&db).expect("bytes"), bytes);
    let recovering = Store::open_for_recovery(&db).expect("state to recover");
    assert_eq!(version(&recovering.connection), 10);
    recovering
        .connection
        .execute("DELETE FROM pending_transactions", [])
        .expect("finished recovery");
    drop(recovering);
    assert_eq!(files(temp.path()), names);
    let store = Store::open(&db).expect("migrated state");
    assert_eq!(version(&store.connection), 11);
}

#[test]
fn an_unfinished_stack_blocks_the_change() {
    let (_temp, db) = schema_ten();
    Connection::open(&db)
        .expect("database")
        .execute("INSERT INTO pending_stacks VALUES ('stack','/game')", [])
        .expect("pending stack");

    let error = Store::open(&db).err().expect("pending stack");

    assert_eq!(code_of(&error), Some(ErrorCode::PendingTransaction));
}

#[test]
fn a_failure_at_each_step_keeps_the_old_database() {
    for step in [Step::BackedUp, Step::Changed] {
        let (temp, db) = schema_ten();
        let bytes = fs::read(&db).expect("bytes");
        let names = files(temp.path());
        let mut connection = Connection::open(&db).expect("database");

        let error = run(&mut connection, &db, &mut |reached| {
            anyhow::ensure!(reached != step, "injected failure");
            Ok(())
        })
        .expect_err("injected failure");

        assert!(format!("{error:#}").contains("The database is unchanged"));
        drop(connection);
        assert_eq!(fs::read(&db).expect("bytes"), bytes, "{step:?}");
        assert_eq!(files(temp.path()), names, "{step:?}");
        Store::open(&db).expect("the next open succeeds");
    }
}

#[test]
fn a_failed_commit_keeps_the_backup() {
    let (temp, db) = schema_ten();
    let before = rows(&read(&db));
    let mut connection = Connection::open(&db).expect("database");
    connection
        .busy_timeout(std::time::Duration::ZERO)
        .expect("timeout");
    let reader = read(&db);
    reader
        .execute_batch("BEGIN; SELECT count(*) FROM game_installations;")
        .expect("open read");

    let error = run(&mut connection, &db, &mut |_| Ok(())).expect_err("blocked commit");

    let backup = temp.path().join("state.sqlite.schema-10.backup");
    let message = format!("{error:#}");
    assert!(message.contains(&backup.display().to_string()), "{message}");
    assert!(!message.contains("unchanged"), "{message}");
    assert!(message.contains("run the command again"), "{message}");
    assert_eq!(rows(&read(&backup)), before);
    drop((reader, connection));
    let store = Store::open(&db).expect("the next open succeeds");
    assert_eq!(version(&store.connection), 11);
}

#[test]
fn an_earlier_backup_is_never_replaced() {
    let (temp, db) = schema_ten();
    let first = temp.path().join("state.sqlite.schema-10.backup");
    fs::write(&first, "earlier").expect("earlier backup");

    Store::open(&db).expect("migrated state");

    assert_eq!(fs::read(&first).expect("earlier backup"), b"earlier");
    let second = temp.path().join("state.sqlite.schema-10.2.backup");
    assert_eq!(version(&read(&second)), 10);
}

#[test]
fn a_schema_ten_database_with_another_layout_is_refused_unchanged() {
    let (temp, db) = schema_ten();
    add_pending(&db);
    Connection::open(&db)
        .expect("database")
        .execute_batch("DROP TABLE nexus_provenance")
        .expect("another layout");
    let bytes = fs::read(&db).expect("bytes");
    let names = files(temp.path());

    for error in [
        Store::open(&db).err().expect("read-write open"),
        Store::open_for_recovery(&db).err().expect("recovery open"),
        Store::open_readonly(&db).err().expect("read-only open"),
    ] {
        assert_eq!(code_of(&error), Some(ErrorCode::StateSchemaMismatch));
        let message = format!("{error:#}");
        assert!(message.contains("has schema version 10"), "{message}");
    }
    assert_eq!(fs::read(&db).expect("bytes"), bytes);
    assert_eq!(files(temp.path()), names);
}

#[test]
fn recovery_checks_the_layout_before_it_looks_for_unfinished_work() {
    let (_temp, db) = schema_ten();
    Connection::open(&db)
        .expect("database")
        .execute_batch("DROP TABLE nexus_provenance; DROP TABLE pending_transactions")
        .expect("another layout");
    let error = Store::open_for_recovery(&db).err().expect("recovery open");
    assert_eq!(code_of(&error), Some(ErrorCode::StateSchemaMismatch));
}

#[test]
fn recovery_refuses_an_earlier_schema_unchanged() {
    for earlier in [0, 1, 9] {
        let (temp, db) = schema_ten();
        add_pending(&db);
        Connection::open(&db)
            .expect("database")
            .pragma_update(None, "user_version", earlier)
            .expect("earlier version");
        let bytes = fs::read(&db).expect("bytes");
        let names = files(temp.path());

        let error = Store::open_for_recovery(&db).err().expect("earlier schema");

        assert_eq!(code_of(&error), Some(ErrorCode::StateSchemaMismatch));
        assert_eq!(fs::read(&db).expect("bytes"), bytes);
        assert_eq!(files(temp.path()), names);
    }
}

#[test]
fn a_newer_schema_is_refused_unchanged() {
    let (temp, db) = schema_ten();
    drop(Store::open(&db).expect("migrated state"));
    Connection::open(&db)
        .expect("database")
        .pragma_update(None, "user_version", 12)
        .expect("newer version");
    let bytes = fs::read(&db).expect("bytes");
    let names = files(temp.path());

    for error in [
        Store::open(&db).err().expect("read-write open"),
        Store::open_for_recovery(&db).err().expect("recovery open"),
        Store::open_readonly(&db).err().expect("read-only open"),
    ] {
        assert_eq!(code_of(&error), Some(ErrorCode::StateSchemaMismatch));
    }
    assert_eq!(fs::read(&db).expect("bytes"), bytes);
    assert_eq!(files(temp.path()), names);
}

#[test]
fn stop_migration_stub() {
    let Ok(stop_at) = std::env::var(STOP_AT) else {
        return;
    };
    let db = PathBuf::from(std::env::var_os(STOP_DATABASE).expect("database path"));
    let mut connection = Connection::open(&db).expect("database");
    let _ = run(&mut connection, &db, &mut |reached| {
        if format!("{reached:?}") == stop_at {
            std::process::abort();
        }
        Ok(())
    });
}

#[test]
fn a_stopped_process_keeps_the_old_database() {
    for step in [Step::BackedUp, Step::Changed] {
        let (temp, db) = schema_ten();
        let before = rows(&read(&db));
        let output = Command::new(std::env::current_exe().expect("test binary"))
            .args(["--exact", "state::migrate::tests::stop_migration_stub"])
            .env(STOP_AT, format!("{step:?}"))
            .env(STOP_DATABASE, &db)
            .output()
            .expect("stub process");
        assert!(!output.status.success(), "{step:?} did not stop the stub");
        let backup = temp.path().join("state.sqlite.schema-10.backup");
        assert_eq!(rows(&read(&backup)), before, "{step:?}");

        let readonly = Store::open_readonly(&db).expect("read-only state");
        assert_eq!(readonly.list().expect("installations").len(), 1);
        drop(readonly);
        let old = Connection::open(&db).expect("database");
        assert_eq!(version(&old), 10, "{step:?}");
        assert_eq!(rows(&old), before, "{step:?}");
        drop(old);
        let store = Store::open(&db).expect("the next open succeeds");
        assert_eq!(version(&store.connection), 11, "{step:?}");
    }
}
