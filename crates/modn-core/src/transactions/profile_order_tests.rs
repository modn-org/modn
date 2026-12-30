use super::install::Fault;
use super::journal::lock_store;
use super::restore_tests::{Fixture, SHARED};
use super::ToggleAction;
use crate::error::{code_of, ErrorCode};
use crate::profiles;
use std::fs;

fn three(fixture: &mut Fixture) -> [String; 3] {
    ["first", "second", "third"]
        .map(|name| fixture.install(name, format!("{name}-bytes").as_bytes()).id)
}

fn members(fixture: &Fixture, profile: &str) -> Vec<String> {
    profiles::list(&fixture.store, &fixture.game)
        .expect("profiles")
        .into_iter()
        .find(|found| found.name == profile)
        .expect("profile")
        .packages
        .into_iter()
        .map(|package| package.package_id)
        .collect()
}

#[test]
fn an_order_moves_several_mods_and_their_files_in_one_transaction() {
    let mut fixture = Fixture::new();
    let [first, second, third] = three(&mut fixture);
    assert_eq!(
        members(&fixture, "default"),
        [third.clone(), second.clone(), first.clone()]
    );
    let order = [first.clone(), third.clone(), second];

    let plan = fixture
        .store
        .plan_profile_order(&fixture.game, "default", &order)
        .expect("plan");
    assert_eq!(fixture.bytes(), b"third-bytes");
    assert_ne!(members(&fixture, "default"), order);

    let report = fixture
        .store
        .set_profile_order(&fixture.game, "default", &order)
        .expect("order");
    assert_eq!(report, plan);
    assert_eq!(report.changes.len(), 1);
    assert_eq!(report.changes[0].path, SHARED);
    assert_eq!(report.changes[0].action, ToggleAction::Replace);
    assert_eq!(report.changes[0].from.as_deref(), Some(third.as_str()));
    assert_eq!(report.changes[0].to.as_deref(), Some(first.as_str()));
    assert_eq!(members(&fixture, "default"), order);
    assert_eq!(fixture.bytes(), b"first-bytes");
    assert_eq!(fixture.pending(), 0);
}

#[test]
fn a_stopped_order_leaves_the_old_ranks_and_files() {
    let mut fixture = Fixture::new();
    let [first, second, third] = three(&mut fixture);
    let before = members(&fixture, "default");
    {
        let _guard = lock_store(&fixture.store).expect("lock");
        let stopped = fixture.store.set_profile_order_locked(
            &fixture.game,
            "default",
            &[first, second, third],
            Some(Fault::CrashAfter(1)),
        );
        assert!(stopped.is_err(), "the injected stop must fail");
    }
    assert_eq!(fixture.pending(), 1);

    fixture.store.recover().expect("recover");

    assert_eq!(members(&fixture, "default"), before);
    assert_eq!(fixture.bytes(), b"third-bytes");
    assert_eq!(fixture.pending(), 0);
}

#[test]
fn a_refused_order_changes_nothing() {
    let mut fixture = Fixture::new();
    let [first, second, third] = three(&mut fixture);
    let before = members(&fixture, "default");
    fs::remove_dir_all(fixture.store.state_root.join("cache")).expect("remove cache");

    let error = fixture
        .store
        .set_profile_order(&fixture.game, "default", &[first, second, third])
        .expect_err("refuse");

    assert_eq!(code_of(&error), Some(ErrorCode::ProfileArchiveMissing));
    assert_eq!(members(&fixture, "default"), before);
    assert_eq!(fixture.bytes(), b"third-bytes");
    assert_eq!(fixture.pending(), 0);
}

#[test]
fn an_order_keeps_a_file_that_the_user_changed() {
    let mut fixture = Fixture::new();
    let [first, second, third] = three(&mut fixture);
    let before = members(&fixture, "default");
    fs::write(fixture.game.join(SHARED), b"edited").expect("edit");

    let error = fixture
        .store
        .set_profile_order(&fixture.game, "default", &[first, second, third])
        .expect_err("refuse");

    assert_eq!(code_of(&error), Some(ErrorCode::ProfileDrift));
    assert_eq!(members(&fixture, "default"), before);
    assert_eq!(fixture.bytes(), b"edited");
    assert_eq!(fixture.pending(), 0);
}

#[test]
fn an_order_must_name_every_mod_once() {
    let mut fixture = Fixture::new();
    let [first, second, third] = three(&mut fixture);
    let before = members(&fixture, "default");
    let wrong = [
        vec![first.clone(), second.clone()],
        vec![first.clone(), second.clone(), second.clone()],
        vec![first.clone(), second.clone(), third.clone(), third],
        vec![first, second, "txn-unknown".to_owned()],
    ];

    for order in wrong {
        let error = fixture
            .store
            .set_profile_order(&fixture.game, "default", &order)
            .expect_err("refuse");
        assert_eq!(
            code_of(&error),
            Some(ErrorCode::InvalidArguments),
            "{order:?}"
        );
    }
    assert_eq!(members(&fixture, "default"), before);
}

#[test]
fn an_order_of_an_inactive_profile_changes_only_its_ranks() {
    let mut fixture = Fixture::new();
    let [first, second, third] = three(&mut fixture);
    profiles::create(&mut fixture.store, &fixture.game, "spare", Some("default")).expect("copy");
    let order = [first, second, third];

    let report = fixture
        .store
        .set_profile_order(&fixture.game, "spare", &order)
        .expect("order");

    assert!(!report.active);
    assert!(report.changes.is_empty());
    assert_eq!(members(&fixture, "spare"), order);
    assert_ne!(members(&fixture, "default"), order);
    assert_eq!(fixture.bytes(), b"third-bytes");
}
