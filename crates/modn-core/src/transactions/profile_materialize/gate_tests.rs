use super::super::restore_tests::Fixture;
use crate::error::{code_of, ErrorCode};
use crate::profiles::{self, Placement};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq, Eq)]
struct Snapshot {
    game: BTreeMap<PathBuf, Vec<u8>>,
    profile_packages: Vec<Vec<String>>,
    managed_files: Vec<Vec<String>>,
    pending_transactions: Vec<Vec<String>>,
    pending_stacks: Vec<Vec<String>>,
}

fn game_files(game: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn visit(root: &Path, dir: &Path, files: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(dir).expect("read game dir") {
            let path = entry.expect("game entry").path();
            if path.is_dir() {
                visit(root, &path, files);
            } else {
                let relative = path.strip_prefix(root).expect("relative").to_path_buf();
                files.insert(relative, fs::read(&path).expect("game file bytes"));
            }
        }
    }
    let mut files = BTreeMap::new();
    visit(game, game, &mut files);
    files
}

fn dump(fixture: &Fixture, sql: &str) -> Vec<Vec<String>> {
    let mut statement = fixture.store.connection.prepare(sql).expect("query");
    let columns = statement.column_count();
    let mut rows = statement.query([]).expect("rows");
    let mut out = Vec::new();
    while let Some(row) = rows.next().expect("row") {
        let mut values = Vec::with_capacity(columns);
        for index in 0..columns {
            let value = row.get_ref(index).expect("value");
            values.push(format!("{value:?}"));
        }
        out.push(values);
    }
    out
}

fn snapshot(fixture: &Fixture) -> Snapshot {
    Snapshot {
        game: game_files(&fixture.game),
        profile_packages: dump(
            fixture,
            "SELECT * FROM profile_packages ORDER BY profile_id, package_id",
        ),
        managed_files: dump(
            fixture,
            "SELECT * FROM managed_files ORDER BY game_path, root, path_key",
        ),
        pending_transactions: dump(fixture, "SELECT * FROM pending_transactions ORDER BY id"),
        pending_stacks: dump(fixture, "SELECT * FROM pending_stacks ORDER BY id"),
    }
}

fn insert_pending_stack(fixture: &Fixture) {
    fixture
        .store
        .connection
        .execute(
            "INSERT INTO pending_stacks(id,game_path) VALUES ('stack-gate',?1)",
            [fixture.game.to_string_lossy().as_ref()],
        )
        .expect("pending stack");
}

fn assert_refused(error: anyhow::Error) {
    assert_eq!(code_of(&error), Some(ErrorCode::PendingTransaction));
    let message = format!("{error:#}");
    assert!(
        message.contains("unfinished installation stack"),
        "{message}"
    );
    assert!(message.contains("modn recover"), "{message}");
}

fn assert_stack_gate(fixture: &Fixture, snapshot_before: &Snapshot) {
    assert!(snapshot_before.pending_transactions.is_empty());
    assert_eq!(snapshot(fixture), *snapshot_before);
}

#[test]
fn profile_toggle_active_refuses_pending_stack_without_changes() {
    let mut fixture = Fixture::new();
    fixture.install("first", b"first-bytes");
    let second = fixture.install("second", b"second-bytes");
    insert_pending_stack(&fixture);
    let before = snapshot(&fixture);

    let error = fixture
        .store
        .profile_toggle(&fixture.game, "default", &second.id, false)
        .expect_err("pending stack must block active profile toggle");

    assert_refused(error);
    assert_stack_gate(&fixture, &before);
}

#[test]
fn profile_toggle_inactive_refuses_pending_stack_without_changes() {
    let mut fixture = Fixture::new();
    let first = fixture.install("first", b"first-bytes");
    profiles::create(&mut fixture.store, &fixture.game, "spare", Some("default"))
        .expect("create spare");
    insert_pending_stack(&fixture);
    let before = snapshot(&fixture);

    let error = fixture
        .store
        .profile_toggle(&fixture.game, "spare", &first.id, false)
        .expect_err("pending stack must block inactive profile toggle");

    assert_refused(error);
    assert_stack_gate(&fixture, &before);
}

#[test]
fn apply_profile_refuses_pending_stack_without_changes() {
    let mut fixture = Fixture::new();
    let first = fixture.install("first", b"first-bytes");
    let second = fixture.install("second", b"second-bytes");
    fixture
        .store
        .move_priority(&fixture.game, "default", &first.id, &Placement::Rank(1))
        .expect("reorder");
    insert_pending_stack(&fixture);
    let before = snapshot(&fixture);

    let error = fixture
        .store
        .apply_profile(&fixture.game, Some("default"))
        .expect_err("pending stack must block profile apply");

    assert_refused(error);
    assert_stack_gate(&fixture, &before);
    assert_eq!(fixture.bytes(), b"second-bytes");
    assert_eq!(fixture.winner(), Some(second.id));
}

#[test]
fn move_priority_refuses_pending_stack_without_changes() {
    let mut fixture = Fixture::new();
    let first = fixture.install("first", b"first-bytes");
    fixture.install("second", b"second-bytes");
    insert_pending_stack(&fixture);
    let before = snapshot(&fixture);

    let error = fixture
        .store
        .move_priority(&fixture.game, "default", &first.id, &Placement::Rank(1))
        .expect_err("pending stack must block move_priority");

    assert_refused(error);
    assert_stack_gate(&fixture, &before);
}

#[test]
fn set_priority_applied_ranks_refuses_pending_stack_without_changes() {
    let mut fixture = Fixture::new();
    let first = fixture.install("first", b"first-bytes");
    fixture.install("second", b"second-bytes");
    insert_pending_stack(&fixture);
    let before = snapshot(&fixture);

    let error = fixture
        .store
        .set_priority_applied(
            &fixture.game,
            "default",
            &first.id,
            &Placement::Rank(1),
            false,
        )
        .expect_err("pending stack must block rank-only priority move");

    assert_refused(error);
    assert_stack_gate(&fixture, &before);
}

#[test]
fn set_priority_applied_with_files_refuses_pending_stack_without_changes() {
    let mut fixture = Fixture::new();
    let first = fixture.install("first", b"first-bytes");
    fixture.install("second", b"second-bytes");
    insert_pending_stack(&fixture);
    let before = snapshot(&fixture);

    let error = fixture
        .store
        .set_priority_applied(
            &fixture.game,
            "default",
            &first.id,
            &Placement::Rank(1),
            true,
        )
        .expect_err("pending stack must block priority apply");

    assert_refused(error);
    assert_stack_gate(&fixture, &before);
}
