use super::catalog_tests::{reference, Fixture};
use super::withdrawal::{RemovalCommit, WithdrawalKind};
use super::CatalogRelease;
use crate::approval::{Capabilities, StagedApproval};
use crate::history::HistoryContext;
use crate::progress::{CancellationToken, OperationControl, ProgressEvent};
use std::collections::BTreeSet;
use std::fs;
use std::sync::{Arc, Mutex};

fn release(mod_id: &str) -> CatalogRelease {
    CatalogRelease::new(reference(mod_id), Vec::new())
}

fn recording() -> (OperationControl, Arc<Mutex<Vec<ProgressEvent>>>) {
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&events);
    let control = OperationControl::new(CancellationToken::new(), move |event| {
        sink.lock().expect("event log").push(event.clone());
    });
    (control, events)
}

fn commit_labels(events: &Arc<Mutex<Vec<ProgressEvent>>>) -> Vec<Option<String>> {
    events
        .lock()
        .expect("event log")
        .iter()
        .filter_map(|event| match event {
            ProgressEvent::Commit { package } => Some(package.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_failed_removal_does_not_leak_its_commit_label() {
    let mut fixture = Fixture::new();
    let first = fixture.archive("first");
    let second = fixture.archive("second");
    fixture.install_release(&first, release("first")).unwrap();
    let package = fixture
        .install_release(&second, release("second"))
        .unwrap();
    let game = fixture.game.clone();
    let (_control, _events) = recording();
    let mut stale = RemovalCommit::default();
    fixture
        .store
        .begin_removal(&game, "missing", &mut stale)
        .unwrap();
    assert!(fixture
        .store
        .uninstall_locked(&game, "missing", &mut stale)
        .is_err());
    drop(stale);

    let (control, events) = recording();
    fixture.store.set_control(control);
    fixture.store.uninstall(&game, &package.id).unwrap();

    assert_eq!(
        commit_labels(&events),
        vec![Some(reference("second").to_string())]
    );
}

#[test]
fn a_failed_operation_clears_the_previous_commit_id() {
    let mut fixture = Fixture::new();
    let archive = fixture.archive("mod");
    fixture
        .store
        .set_history_context(HistoryContext::new("test-game", fixture.game.clone()));
    let package = fixture.install_release(&archive, release("mod")).unwrap();
    assert_eq!(
        fixture.store.committed_operation_id(),
        Some(package.id.as_str())
    );

    let game = fixture.game.clone();
    assert!(fixture.store.uninstall(&game, "missing").is_err());
    assert_eq!(fixture.store.committed_operation_id(), None);
}

fn staged_count(fixture: &Fixture) -> usize {
    format!("{:?}", fixture.store.approvals)
        .matches("StagedApproval")
        .count()
}

#[test]
fn a_failed_operation_discards_staged_approvals() {
    let mut fixture = Fixture::new();
    fixture.store.stage_approvals(vec![StagedApproval {
        game: fixture.game.clone(),
        reference: reference("mod"),
        capabilities: Capabilities::new(true, Vec::<String>::new()),
    }]);
    assert_eq!(staged_count(&fixture), 1);

    let game = fixture.game.clone();
    assert!(fixture.store.uninstall(&game, "missing").is_err());
    assert_eq!(staged_count(&fixture), 0);
}

#[test]
fn undo_member_journals_recover_in_member_order() {
    let mut fixture = Fixture::new();
    let first = fixture.archive("first");
    let second = fixture.archive("second");
    let a = fixture.install_release(&first, release("first")).unwrap();
    let b = fixture.install_release(&second, release("second")).unwrap();
    let game = fixture.game.clone();
    let allowed = BTreeSet::from([a.id.clone(), b.id.clone()]);
    let base = fixture.store.removal_base().unwrap();
    let mut commit = RemovalCommit::default();
    fixture
        .store
        .begin_removal(&game, &a.id, &mut commit)
        .unwrap();
    for (index, id) in [&a.id, &b.id].into_iter().enumerate() {
        commit.set_journal_id(format!("txn-{base}-{index:04}"));
        fixture
            .store
            .withdraw_member_locked(&game, id, &allowed, &mut commit)
            .unwrap();
    }
    let ids: Vec<String> = fixture
        .store
        .pending()
        .unwrap()
        .into_iter()
        .map(|journal| journal.id)
        .collect();
    assert_eq!(
        ids,
        vec![format!("txn-{base}-0000"), format!("txn-{base}-0001")]
    );

    fixture.store.recover().unwrap();
    assert!(fixture.store.pending().unwrap().is_empty());
    assert_eq!(fixture.store.installed(&game).unwrap().len(), 2);
    assert!(fixture.game.join("pack/first.plugin").is_file());
    assert!(fixture.game.join("pack/second.plugin").is_file());
}

#[test]
fn an_unproven_staged_install_directory_is_pruned_when_empty() {
    let mut fixture = Fixture::new();
    let id = "txn-unproven";
    let game = fixture.game.to_string_lossy().into_owned();
    fixture
        .store
        .connection
        .execute(
            "INSERT INTO pending_transactions(id,action,status,game_path,package_id)
             VALUES (?1,'install','pending',?2,?1)",
            rusqlite::params![id, game],
        )
        .unwrap();
    fixture
        .store
        .connection
        .execute(
            "INSERT INTO pending_directories(transaction_id,ord,root,relative_path,identity)
             VALUES (?1,0,'game','mods',NULL)",
            [id],
        )
        .unwrap();
    let staged = fixture.game.join("mods/.modn-txn-txn-unproven-dir-0.tmp");
    fs::create_dir_all(staged.join("nested/empty")).unwrap();

    fixture.store.recover().unwrap();

    assert!(!fixture.game.join("mods").exists());
    assert_eq!(fixture.count("pending_transactions"), 0);
}

#[test]
fn a_failed_forced_cleanup_discards_its_commit_label() {
    let mut fixture = Fixture::new();
    let archive = fixture.archive("mod");
    fixture.install_release(&archive, release("mod")).unwrap();
    let game = fixture.game.clone();
    let mut stale = RemovalCommit::default();
    fixture
        .store
        .begin_removal(&game, "missing", &mut stale)
        .unwrap();
    let error = fixture.store.uninstall_kind_locked(
        &game,
        "missing",
        WithdrawalKind::ForcedCleanup,
        None,
        &mut stale,
    );
    assert!(error.is_err());
    drop(stale);

    let (control, events) = recording();
    fixture.store.set_control(control);
    let installed = fixture.store.installed(&game).unwrap()[0].id.clone();
    fixture.store.uninstall(&game, &installed).unwrap();
    assert_eq!(
        commit_labels(&events),
        vec![Some(reference("mod").to_string())]
    );
}
