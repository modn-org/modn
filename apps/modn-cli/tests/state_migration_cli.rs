#[path = "support/main_bucket.rs"]
mod main_bucket;

#[path = "support/catalog.rs"]
mod support;

use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use support::{error, Fixture};

fn schema_ten() -> (Fixture, PathBuf) {
    let fixture = Fixture::new();
    fixture.register();
    let db = fixture.state.join("state.sqlite");
    execute(
        &db,
        "DROP TABLE provider_provenance; DROP TABLE settings_folders; PRAGMA user_version = 10;",
    );
    (fixture, db)
}

fn execute(db: &PathBuf, sql: &str) {
    rusqlite::Connection::open(db)
        .expect("state database")
        .execute_batch(sql)
        .expect("state change");
}

fn version(db: &PathBuf) -> i64 {
    rusqlite::Connection::open(db)
        .expect("state database")
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .expect("schema version")
}

fn json(fixture: &Fixture, args: &[&str]) -> Value {
    let output = fixture.run(args);
    assert!(output.status.success(), "{}", error(&output));
    serde_json::from_slice(&output.stdout).expect("JSON report")
}

#[test]
fn reads_keep_schema_ten_and_the_next_write_changes_it() {
    let (fixture, db) = schema_ten();
    let bytes = fs::read(&db).expect("bytes");
    let backup = fixture.state.join("state.sqlite.schema-10.backup");

    let before = json(&fixture, &["--json", "game", "list"]);

    assert_eq!(before.as_array().map(Vec::len), Some(1));
    assert_eq!(fs::read(&db).expect("bytes"), bytes);
    let unconfirmed = fixture.run(&["recover"]);
    assert!(error(&unconfirmed).contains("--yes"));
    assert_eq!(fs::read(&db).expect("bytes"), bytes);
    assert!(!backup.exists());
    fixture.register();
    assert_eq!(version(&db), 11);
    assert_eq!(version(&backup), 10);
    assert_eq!(json(&fixture, &["--json", "game", "list"]), before);
}

#[test]
fn recover_finishes_a_schema_ten_transaction_before_the_change() {
    let (fixture, db) = schema_ten();
    execute(
        &db,
        "INSERT INTO pending_transactions(id,action,status,game_path,package_id)
         SELECT 'pending','install','pending',path,'new' FROM game_installations;",
    );
    let register = ["--json", "game", "add", "test-game", "--path"];

    let blocked = fixture.run_paths(&register, &[&fixture.game]);

    let report: Value = serde_json::from_slice(&blocked.stderr).expect("JSON error");
    assert_eq!(report["error"], "PENDING_TRANSACTION", "{report}");
    assert_eq!(version(&db), 10);
    let recovered = json(&fixture, &["--json", "recover", "--yes"]);
    assert_eq!(recovered["recovered"], 1);
    assert_eq!(version(&db), 10);
    fixture.register();
    assert_eq!(version(&db), 11);
}
