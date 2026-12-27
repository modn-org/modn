use super::undo_tests::{
    code, deploy, newest, pending_count, run, snapshot_names, Fixture, FIRST_SCRIPT, GAME_ID,
};
use crate::error::ErrorCode;
use crate::state::Store;

const BLOCK_HISTORY: &str = "CREATE TRIGGER block_history BEFORE INSERT ON history_operations
     BEGIN SELECT RAISE(ABORT, 'history is blocked'); END";

fn execute(store: &Store, sql: &str) {
    store.connection.execute_batch(sql).expect("fixture SQL");
}

fn journal_action(store: &Store) -> String {
    store
        .connection
        .query_row("SELECT action FROM pending_transactions", [], |row| {
            row.get(0)
        })
        .expect("one pending transaction")
}

fn assert_deploy_is_recoverable(fixture: &Fixture, store: &mut Store) {
    assert_eq!(journal_action(store), "deploy");
    assert_eq!(pending_count(store), 2);
    assert_eq!(snapshot_names(store).len(), 1);
    assert!(fixture.installation().join("mods/one.txt").exists());
    assert_eq!(fixture.read("mods/keep.txt"), b"before");

    assert_eq!(store.recover().expect("recover"), 1);

    assert!(!fixture.installation().join("mods/one.txt").exists());
    assert_eq!(fixture.read("mods/keep.txt"), b"before");
    assert_eq!(pending_count(store), 0);
    assert!(snapshot_names(store).is_empty());
    assert!(store.history(Some(GAME_ID)).expect("history").is_empty());
    assert!(store
        .generated_files(&fixture.installation())
        .expect("generated")
        .is_empty());
}

#[test]
fn a_failed_deploy_commit_keeps_the_journal_for_recovery() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    fixture.write("mods/keep.txt", b"before");
    fixture.install_tool(FIRST_SCRIPT);
    execute(&store, BLOCK_HISTORY);

    let error = run(&fixture, &mut store).expect_err("blocked commit");

    assert_eq!(code(&error), ErrorCode::StateError);
    assert!(
        format!("{error:#}").contains("history is blocked"),
        "{error:#}"
    );
    assert_deploy_is_recoverable(&fixture, &mut store);
}

#[test]
fn a_failed_deploy_prepare_keeps_the_journal_for_recovery() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    fixture.write("mods/keep.txt", b"before");
    fixture.install_tool(FIRST_SCRIPT);
    execute(&store, "ALTER TABLE managed_files RENAME TO hidden_files");

    let error = run(&fixture, &mut store).expect_err("unreadable ownership");
    execute(&store, "ALTER TABLE hidden_files RENAME TO managed_files");

    assert_eq!(code(&error), ErrorCode::StateError);
    assert_deploy_is_recoverable(&fixture, &mut store);
}

#[test]
fn a_failed_undo_commit_rolls_back_at_once() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    deploy(&fixture, &mut store, FIRST_SCRIPT);
    let target = newest(&store);
    let deployed = fixture.read("mods/one.txt");
    let names = snapshot_names(&store);
    let generated = store
        .generated_files(&fixture.installation())
        .expect("generated");
    execute(&store, BLOCK_HISTORY);

    let error = store.undo_deploy(&target).expect_err("blocked commit");

    assert!(
        format!("{error:#}").contains("history is blocked"),
        "{error:#}"
    );
    assert_eq!(store.committed_operation_id(), None);
    assert_eq!(fixture.read("mods/one.txt"), deployed);
    assert_eq!(snapshot_names(&store), names);
    assert_eq!(
        store
            .generated_files(&fixture.installation())
            .expect("generated"),
        generated
    );
    assert_eq!(store.history(Some(GAME_ID)).expect("history").len(), 1);
    assert_eq!(pending_count(&store), 0);
}

#[test]
fn a_failed_journal_write_removes_the_snapshot_before_the_tool_runs() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    fixture.install_tool(FIRST_SCRIPT);
    execute(
        &store,
        "CREATE TRIGGER block_journal BEFORE INSERT ON pending_deploys
         BEGIN SELECT RAISE(ABORT, 'journal is blocked'); END",
    );

    let error = run(&fixture, &mut store).expect_err("blocked journal");

    assert!(
        format!("{error:#}").contains("journal is blocked"),
        "{error:#}"
    );
    assert!(!fixture.installation().join("mods/one.txt").exists());
    assert_eq!(pending_count(&store), 0);
    assert!(snapshot_names(&store).is_empty());
}
