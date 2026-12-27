use super::Capabilities;
use crate::state::Store;
use std::path::Path;
use tempfile::tempdir;

fn game() -> &'static Path {
    Path::new("C:/Games/Example")
}

#[test]
fn record_and_widen_keep_every_approved_capability() {
    let temp = tempdir().expect("fixture");
    let db = temp.path().join("state.sqlite");
    let mut store = Store::open(&db).expect("state");
    assert_eq!(
        store.approval(game(), "main", "mod").expect("approval"),
        None
    );

    let first = Capabilities::new(true, ["engine/tools/first.exe", "engine/tools/second.exe"]);
    store
        .record_approval(game(), "main", "mod", &first)
        .expect("record");
    assert_eq!(
        store.approval(game(), "main", "mod").expect("approval"),
        Some(first.clone())
    );

    let later = Capabilities::new(false, ["engine/tools/third.exe"]);
    store
        .record_approval(game(), "main", "mod", &later)
        .expect("widen");
    let stored = store
        .approval(game(), "main", "mod")
        .expect("approval")
        .expect("row");
    assert!(
        stored.native_injector,
        "a dropped capability stays approved"
    );
    assert_eq!(
        stored.executables,
        first
            .executables
            .union(&later.executables)
            .cloned()
            .collect()
    );
}

#[test]
fn approvals_are_scoped_to_one_game_installation_bucket_and_mod() {
    let temp = tempdir().expect("fixture");
    let db = temp.path().join("state.sqlite");
    let mut store = Store::open(&db).expect("state");
    store
        .record_approval(
            game(),
            "main",
            "mod",
            &Capabilities::new(false, ["engine/tools/a.exe"]),
        )
        .expect("record");
    assert!(store
        .approval(Path::new("C:/Games/Other"), "main", "mod")
        .expect("other game")
        .is_none());
    assert!(store
        .approval(game(), "main", "other-mod")
        .expect("other mod")
        .is_none());
    assert!(store
        .approval(game(), "other-bucket", "mod")
        .expect("other bucket")
        .is_none());
}

#[test]
fn schema_step_records_the_current_version_and_reopening_keeps_approvals() {
    let temp = tempdir().expect("fixture");
    let db = temp.path().join("state.sqlite");
    let mut store = Store::open(&db).expect("state");
    store
        .record_approval(
            game(),
            "main",
            "mod",
            &Capabilities::new(true, Vec::<String>::new()),
        )
        .expect("record");
    let version: i64 = store
        .connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .expect("version");
    assert_eq!(version, 10);
    drop(store);

    let reopened = Store::open_readonly(&db).expect("read-only state");
    assert_eq!(
        reopened
            .approval(game(), "main", "mod")
            .expect("approval")
            .map(|stored| stored.native_injector),
        Some(true)
    );
}

#[test]
fn a_table_without_a_bucket_column_loses_its_approvals() {
    let temp = tempdir().expect("fixture");
    let db = temp.path().join("state.sqlite");
    let approved = Capabilities::new(true, ["engine/tools/a.exe"]);
    let store = Store::open(&db).expect("state");
    store
        .connection
        .execute_batch(
            "DROP TABLE mod_approvals;
             CREATE TABLE mod_approvals (
                 game_path TEXT NOT NULL,
                 mod_id TEXT NOT NULL,
                 native_injector INTEGER NOT NULL DEFAULT 0,
                 executables TEXT NOT NULL DEFAULT '[]',
                 approved_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
                 PRIMARY KEY (game_path, mod_id)
             );",
        )
        .expect("table without a bucket column");
    store
        .connection
        .execute(
            "INSERT INTO mod_approvals (game_path, mod_id, native_injector) VALUES (?1, 'mod', 1)",
            [game().to_string_lossy()],
        )
        .expect("approval without a bucket");
    drop(store);

    let mut store = Store::open(&db).expect("reopened state");
    let kept: i64 = store
        .connection
        .query_row("SELECT COUNT(*) FROM mod_approvals", [], |row| row.get(0))
        .expect("row count");
    assert_eq!(kept, 0, "an approval of an unknown bucket must not survive");
    assert_eq!(
        store.approval(game(), "main", "mod").expect("approval"),
        None
    );
    store
        .record_approval(game(), "main", "mod", &approved)
        .expect("the user approves again");
    assert_eq!(
        store.approval(game(), "main", "mod").expect("approval"),
        Some(approved)
    );
}
