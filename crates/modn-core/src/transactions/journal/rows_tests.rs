use super::*;
use tempfile::{tempdir, TempDir};

const TABLES: [&str; 10] = [
    "pending_transactions",
    "pending_files",
    "pending_directories",
    "pending_created_directories",
    "pending_links",
    "link_recorded_journals",
    "pending_overrides",
    "pending_restores",
    "pending_profile_switches",
    "pending_deploys",
];

fn store() -> (TempDir, Store) {
    let dir = tempdir().expect("fixture");
    let store = Store::open(&dir.path().join("state/state.sqlite")).expect("store");
    (dir, store)
}

fn open_journal(store: &Store, dir: &TempDir, id: &str, status: JournalStatus) {
    open(
        &store.connection,
        &NewJournal {
            id,
            action: JournalAction::Install,
            status,
            game: dir.path(),
            package_id: id,
            archive_blake3: None,
        },
    )
    .expect("journal");
}

fn status(store: &Store, id: &str) -> String {
    store
        .connection
        .query_row(
            "SELECT status FROM pending_transactions WHERE id=?1",
            [id],
            |row| row.get(0),
        )
        .expect("status")
}

#[test]
fn only_a_pending_journal_can_be_committed() {
    let (dir, store) = store();
    open_journal(&store, &dir, "txn-staging", JournalStatus::Staging);
    open_journal(&store, &dir, "txn-pending", JournalStatus::Pending);

    for id in ["txn-staging", "txn-missing"] {
        let error = mark_committed(&store.connection, id, "install").expect_err("not pending");
        assert_eq!(
            error.to_string(),
            format!("install journal {id} is no longer pending; run 'modn recover'")
        );
    }
    assert_eq!(status(&store, "txn-staging"), "staging");

    mark_committed(&store.connection, "txn-pending", "install").expect("commit");
    assert_eq!(status(&store, "txn-pending"), "committed");
    mark_committed(&store.connection, "txn-pending", "install").expect_err("already committed");
}

#[test]
fn closing_a_journal_removes_its_rows_from_every_table() {
    let (dir, store) = store();
    for id in ["txn-a", "txn-b"] {
        open_journal(&store, &dir, id, JournalStatus::Pending);
        store
            .connection
            .execute_batch(&format!(
                "INSERT INTO pending_files VALUES ('{id}',0,'game','a','digest',1);
                 INSERT INTO pending_directories VALUES ('{id}',0,'game','d',NULL);
                 INSERT INTO pending_created_directories VALUES ('{id}',0,'game','c',NULL,NULL);
                 INSERT INTO pending_links VALUES ('{id}',0);
                 INSERT INTO link_recorded_journals VALUES ('{id}');
                 INSERT INTO pending_overrides VALUES ('{id}',0,'game','a','old','digest',1);
                 INSERT INTO pending_restores VALUES ('{id}',0,'old','a','digest',1);
                 INSERT INTO pending_profile_switches VALUES ('{id}','game','from','to');
                 INSERT INTO pending_deploys VALUES ('{id}','snapshot','tool','[]','[]');"
            ))
            .expect("rows");
    }

    close(&store.connection, "txn-a").expect("close");

    for table in TABLES {
        let count: i64 = store
            .connection
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .expect("count");
        assert_eq!(count, 1, "{table} keeps only the other journal's row");
    }
}
