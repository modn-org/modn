//! Journals fail closed on states and roots that no writer records, and a
//! profile commit refuses to overwrite a drifted winner row.

use super::profile_toggle::CommitFile;
use super::profile_toggle_apply::apply_winners;
use super::restore::PendingRestore;
use crate::state::Store;
use rusqlite::params;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn store() -> (TempDir, Store) {
    let dir = tempfile::tempdir().expect("fixture");
    let store = Store::open(&dir.path().join("state/state.sqlite")).expect("store");
    (dir, store)
}

fn insert_transaction(store: &Store, id: &str, action: &str, status: &str, game: &Path) {
    store
        .connection
        .execute(
            "INSERT INTO pending_transactions(id,action,status,game_path,package_id)
             VALUES (?1,?2,?3,?4,'pkg')",
            params![id, action, status, game.to_string_lossy().as_ref()],
        )
        .expect("journal row");
}

fn pending_count(store: &Store) -> i64 {
    store
        .connection
        .query_row("SELECT COUNT(*) FROM pending_transactions", [], |row| {
            row.get(0)
        })
        .expect("pending count")
}

fn game_path(dir: &TempDir) -> PathBuf {
    let game = dir.path().join("game");
    std::fs::create_dir_all(&game).expect("game");
    game
}

#[test]
fn unknown_journal_state_without_files_stays_pending() {
    let (dir, mut store) = store();
    let game = game_path(&dir);
    for (action, status) in [
        ("bogus", "pending"),
        ("profile_toggle", "bogus"),
        ("install", "bogus"),
        ("deploy", "bogus"),
    ] {
        let id = format!("txn-{action}-{status}");
        insert_transaction(&store, &id, action, status, &game);
        let error = store.recover().expect_err("unknown state must fail closed");
        assert!(error.to_string().contains("unknown"), "{error:#}");
        assert_eq!(
            pending_count(&store),
            1,
            "{action}/{status} must stay pending"
        );
        store
            .connection
            .execute("DELETE FROM pending_transactions", [])
            .expect("reset");
    }
}

#[test]
fn unknown_pending_file_root_fails_closed() {
    let (dir, mut store) = store();
    let game = game_path(&dir);
    insert_transaction(&store, "txn-root-file", "install", "pending", &game);
    store
        .connection
        .execute(
            "INSERT INTO pending_files(transaction_id,ord,root,relative_path,blake3,bytes)
             VALUES ('txn-root-file',0,'bogus','archive/pc/mod/x.archive','digest',1)",
            [],
        )
        .expect("pending file");
    let error = store.recover().expect_err("unknown file root");
    assert!(
        error.to_string().contains("unknown journal root"),
        "{error:#}"
    );
    assert_eq!(pending_count(&store), 1);
}

#[test]
fn unknown_pending_directory_root_fails_closed() {
    let (dir, mut store) = store();
    let game = game_path(&dir);
    insert_transaction(&store, "txn-root-dir", "install", "pending", &game);
    store
        .connection
        .execute(
            "INSERT INTO pending_directories(transaction_id,ord,root,relative_path)
             VALUES ('txn-root-dir',0,'bogus','archive/pc/mod')",
            [],
        )
        .expect("pending directory");
    let error = store.recover().expect_err("unknown directory root");
    assert!(
        error.to_string().contains("unknown journal root"),
        "{error:#}"
    );
    assert_eq!(pending_count(&store), 1);
}

#[test]
fn unknown_pending_override_root_fails_closed() {
    let (dir, mut store) = store();
    let game = game_path(&dir);
    insert_transaction(&store, "txn-root-override", "install", "pending", &game);
    store
        .connection
        .execute_batch(
            "INSERT INTO pending_files(transaction_id,ord,root,relative_path,blake3,bytes)
                 VALUES ('txn-root-override',0,'game','archive/pc/mod/x.archive','digest',1);
             INSERT INTO pending_overrides(transaction_id,ord,root,relative_path,package_id,blake3,bytes)
                 VALUES ('txn-root-override',0,'bogus','archive/pc/mod/x.archive','old','old',1);",
        )
        .expect("pending override");
    let error = store.recover().expect_err("unknown override root");
    assert!(
        error.to_string().contains("unknown journal root"),
        "{error:#}"
    );
    assert_eq!(pending_count(&store), 1);
}

fn commit_file(blake3: &str) -> CommitFile {
    CommitFile {
        ordinal: 0,
        root: "game".into(),
        path_key: "key".into(),
        relative_path: "archive/pc/mod/x.archive".into(),
        game_path: "C:/game".into(),
        blake3: blake3.into(),
    }
}

fn pending_restore() -> PendingRestore {
    PendingRestore {
        package_id: "new".into(),
        archive_entry: "x.archive".into(),
        blake3: "new-digest".into(),
        bytes: 3,
    }
}

fn ensure_package(store: &Store, id: &str) {
    store
        .connection
        .execute(
            "INSERT OR IGNORE INTO managed_packages(id,game_path,archive_blake3)
             VALUES (?1,'C:/game','digest')",
            [id],
        )
        .expect("package row");
}

fn insert_winner(store: &Store, blake3: &str) {
    ensure_package(store, "old");
    store
        .connection
        .execute(
            "INSERT INTO managed_files
                 (game_path,root,path_key,relative_path,package_id,blake3,bytes)
             VALUES ('C:/game','game','key','archive/pc/mod/x.archive','old',?1,1)",
            [blake3],
        )
        .expect("winner row");
}

fn apply(
    store: &mut Store,
    files: &[CommitFile],
    restores: &BTreeMap<usize, PendingRestore>,
) -> anyhow::Result<()> {
    ensure_package(store, "new");
    let tx = store.connection.transaction().expect("transaction");
    apply_winners(&tx, files, restores, "default", None)
}

#[test]
fn replace_with_drifted_winner_fails_closed() {
    let (_dir, mut store) = store();
    insert_winner(&store, "drifted");
    let files = [commit_file("expected")];
    let restores = BTreeMap::from([(0, pending_restore())]);
    let error = apply(&mut store, &files, &restores).expect_err("drifted winner row");
    assert!(
        error.to_string().contains("winner row changed"),
        "{error:#}"
    );
}

#[test]
fn replace_with_missing_winner_fails_closed() {
    let (_dir, mut store) = store();
    let files = [commit_file("expected")];
    let restores = BTreeMap::from([(0, pending_restore())]);
    let error = apply(&mut store, &files, &restores).expect_err("missing winner row");
    assert!(
        error.to_string().contains("winner row changed"),
        "{error:#}"
    );
}

#[test]
fn create_colliding_with_a_winner_row_fails_closed() {
    let (_dir, mut store) = store();
    insert_winner(&store, "existing");
    let files = [commit_file("")];
    let restores = BTreeMap::from([(0, pending_restore())]);
    let error = apply(&mut store, &files, &restores).expect_err("colliding winner row");
    assert!(
        error.to_string().contains("already has a winner row"),
        "{error:#}"
    );
}
