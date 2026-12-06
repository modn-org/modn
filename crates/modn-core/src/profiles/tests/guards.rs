//! Guards that keep profile edits away from pending work and the active profile.

use super::fixtures::Fixture;
use super::{create, delete, set_enabled, set_priority, Placement};
use crate::error::{code_of, ErrorCode};

fn insert_pending_journal(fixture: &Fixture) {
    let game_text = fixture.game.to_string_lossy();
    fixture
        .store
        .connection
        .execute(
            "INSERT INTO pending_transactions(id,action,status,game_path,package_id)
             VALUES ('install','install','pending',?1,'witness')",
            [game_text.as_ref()],
        )
        .expect("pending install");
    fixture
        .store
        .connection
        .execute(
            "INSERT INTO pending_overrides
             (transaction_id,ord,root,relative_path,package_id,blake3,bytes)
             VALUES ('install',0,'game','addons/witness.plugin','witness','00',1)",
            [],
        )
        .expect("override witness");
    fixture
        .store
        .connection
        .execute(
            "INSERT INTO pending_transactions(id,action,status,game_path,package_id)
             VALUES ('uninstall','uninstall','pending',?1,'witness')",
            [game_text.as_ref()],
        )
        .expect("pending uninstall");
    fixture
        .store
        .connection
        .execute(
            "INSERT INTO pending_restores
             (transaction_id,ord,package_id,archive_entry,blake3,bytes)
             VALUES ('uninstall',0,'witness','pack/witness.plugin','00',1)",
            [],
        )
        .expect("restore witness");
}

fn insert_pending_stack(fixture: &Fixture) {
    let game_text = fixture.game.to_string_lossy();
    fixture
        .store
        .connection
        .execute(
            "INSERT INTO pending_stacks(id,game_path) VALUES ('stack',?1)",
            [game_text.as_ref()],
        )
        .expect("pending stack");
}

fn witness_counts(fixture: &Fixture) -> (i64, i64) {
    let count = |table: &str| {
        fixture
            .store
            .connection
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .expect("witness count")
    };
    (count("pending_overrides"), count("pending_restores"))
}

#[test]
fn delete_refuses_a_pending_journal_and_keeps_witnesses() {
    let mut fixture = Fixture::new();
    fixture.install("one", "one.plugin");
    create(&mut fixture.store, &fixture.game, "spare", None).expect("spare");
    insert_pending_journal(&fixture);

    let error = delete(&mut fixture.store, &fixture.game, "spare").expect_err("pending journal");

    assert_eq!(code_of(&error), Some(ErrorCode::PendingTransaction));
    assert_eq!(fixture.counts("profiles"), 2);
    assert_eq!(witness_counts(&fixture), (1, 1));
}

#[test]
fn delete_refuses_a_pending_stack_without_changes() {
    let mut fixture = Fixture::new();
    fixture.install("one", "one.plugin");
    create(&mut fixture.store, &fixture.game, "spare", None).expect("spare");
    insert_pending_stack(&fixture);

    let error = delete(&mut fixture.store, &fixture.game, "spare").expect_err("pending stack");

    assert_eq!(code_of(&error), Some(ErrorCode::PendingTransaction));
    assert_eq!(fixture.counts("profiles"), 2);
    assert_eq!(witness_counts(&fixture), (0, 0));
}

#[test]
fn set_priority_refuses_a_pending_journal_and_keeps_witnesses() {
    let mut fixture = Fixture::new();
    let first = fixture.install("one", "one.plugin");
    fixture.install("two", "two.plugin");
    let before = fixture.profile("default").packages;
    insert_pending_journal(&fixture);

    let error = set_priority(
        &mut fixture.store,
        &fixture.game,
        "default",
        &first.id,
        Placement::Rank(1),
    )
    .expect_err("pending journal");

    assert_eq!(code_of(&error), Some(ErrorCode::PendingTransaction));
    assert_eq!(fixture.profile("default").packages, before);
    assert_eq!(witness_counts(&fixture), (1, 1));
}

#[test]
fn set_priority_refuses_a_pending_stack_without_changes() {
    let mut fixture = Fixture::new();
    let first = fixture.install("one", "one.plugin");
    fixture.install("two", "two.plugin");
    let before = fixture.profile("default").packages;
    insert_pending_stack(&fixture);

    let error = set_priority(
        &mut fixture.store,
        &fixture.game,
        "default",
        &first.id,
        Placement::Rank(1),
    )
    .expect_err("pending stack");

    assert_eq!(code_of(&error), Some(ErrorCode::PendingTransaction));
    assert_eq!(fixture.profile("default").packages, before);
    assert_eq!(witness_counts(&fixture), (0, 0));
}

#[test]
fn set_enabled_refuses_a_pending_journal_and_keeps_witnesses() {
    let mut fixture = Fixture::new();
    let first = fixture.install("one", "one.plugin");
    create(&mut fixture.store, &fixture.game, "spare", Some("default")).expect("clone");
    insert_pending_journal(&fixture);

    let error = set_enabled(&mut fixture.store, &fixture.game, "spare", &first.id, false)
        .expect_err("pending journal");

    assert_eq!(code_of(&error), Some(ErrorCode::PendingTransaction));
    assert!(fixture.profile("spare").packages[0].enabled);
    assert_eq!(witness_counts(&fixture), (1, 1));
}

#[test]
fn set_enabled_refuses_a_pending_stack_without_changes() {
    let mut fixture = Fixture::new();
    let first = fixture.install("one", "one.plugin");
    create(&mut fixture.store, &fixture.game, "spare", Some("default")).expect("clone");
    insert_pending_stack(&fixture);

    let error = set_enabled(&mut fixture.store, &fixture.game, "spare", &first.id, false)
        .expect_err("pending stack");

    assert_eq!(code_of(&error), Some(ErrorCode::PendingTransaction));
    assert!(fixture.profile("spare").packages[0].enabled);
    assert_eq!(witness_counts(&fixture), (0, 0));
}

#[test]
fn set_enabled_refuses_the_active_profile_and_names_profile_toggle() {
    let mut fixture = Fixture::new();
    let first = fixture.install("one", "one.plugin");

    let error = set_enabled(
        &mut fixture.store,
        &fixture.game,
        "default",
        &first.id,
        false,
    )
    .expect_err("active profile");

    assert_eq!(code_of(&error), Some(ErrorCode::ProfileActive));
    let message = format!("{error:#}");
    assert!(message.contains("Store::profile_toggle"), "{message}");
    assert!(fixture.profile("default").packages[0].enabled);
}

#[test]
fn set_enabled_flips_an_inactive_profile() {
    let mut fixture = Fixture::new();
    let first = fixture.install("one", "one.plugin");
    create(&mut fixture.store, &fixture.game, "spare", Some("default")).expect("clone");

    set_enabled(&mut fixture.store, &fixture.game, "spare", &first.id, false).expect("disable");

    assert!(!fixture.profile("spare").packages[0].enabled);
    assert!(fixture.profile("default").packages[0].enabled);
}
