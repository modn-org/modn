use super::install::Fault;
use super::journal::lock_store;
use super::profile_materialize::{ProfileToggle, ToggleAction};
use super::restore_tests::Fixture;
use super::{profile_switch, ProfileSwitchOptions};
use crate::error::{code_of, ErrorCode};
use crate::profiles;
use crate::progress::OperationControl;

fn members(fixture: &Fixture, profile: &str) -> Vec<(String, bool)> {
    profiles::list(&fixture.store, &fixture.game)
        .expect("profiles")
        .into_iter()
        .find(|found| found.name == profile)
        .expect("profile")
        .packages
        .into_iter()
        .map(|package| (package.package_id, package.enabled))
        .collect()
}

fn create_and_switch(fixture: &mut Fixture, profile: &str) {
    profiles::create(&mut fixture.store, &fixture.game, profile, None).expect("create");
    switch(fixture, profile);
}

fn switch(fixture: &mut Fixture, profile: &str) {
    profile_switch(
        &mut fixture.store,
        &fixture.game,
        profile,
        ProfileSwitchOptions::new(OperationControl::default()),
    )
    .expect("switch");
}

fn enable(fixture: &mut Fixture, profile: &str, package: &str) -> anyhow::Result<ProfileToggle> {
    fixture
        .store
        .profile_toggle(&fixture.game, profile, package, true)
}

#[test]
fn enable_adds_a_package_of_another_profile() {
    let mut fixture = Fixture::new();
    let first = fixture.install("first", b"first-bytes");
    let second = fixture.install("second", b"second-bytes");
    create_and_switch(&mut fixture, "spare");
    assert!(!fixture.path().exists());

    let report = enable(&mut fixture, "spare", &second.id).expect("add the second mod");
    assert_eq!(report.changes.len(), 1);
    assert_eq!(report.changes[0].action, ToggleAction::Create);
    assert_eq!(fixture.bytes(), b"second-bytes");

    let report = enable(&mut fixture, "spare", &first.id).expect("add the first mod");
    assert_eq!(report.changes[0].action, ToggleAction::Replace);
    assert_eq!(fixture.bytes(), b"first-bytes", "the last mod to join wins");
    assert_eq!(
        members(&fixture, "spare"),
        [(first.id.clone(), true), (second.id.clone(), true)]
    );
    assert_eq!(fixture.pending(), 0);

    switch(&mut fixture, "default");
    assert_eq!(fixture.bytes(), b"second-bytes");
    assert_eq!(
        members(&fixture, "default"),
        [(second.id, true), (first.id, true)]
    );
}

#[test]
fn enable_adds_a_package_to_an_inactive_profile_without_a_file_change() {
    let mut fixture = Fixture::new();
    let only = fixture.install("only", b"only-bytes");
    profiles::create(&mut fixture.store, &fixture.game, "spare", None).expect("create");

    let report = enable(&mut fixture, "spare", &only.id).expect("add");

    assert!(!report.active);
    assert!(report.changes.is_empty());
    assert_eq!(members(&fixture, "spare"), [(only.id, true)]);
    assert_eq!(fixture.bytes(), b"only-bytes");
}

#[test]
fn a_plan_adds_no_package() {
    let mut fixture = Fixture::new();
    let only = fixture.install("only", b"only-bytes");
    create_and_switch(&mut fixture, "spare");

    let plan = fixture
        .store
        .plan_profile_toggle(&fixture.game, "spare", &only.id, true)
        .expect("plan");

    assert_eq!(plan.changes.len(), 1);
    assert_eq!(members(&fixture, "spare"), []);
    assert!(!fixture.path().exists());
}

#[test]
fn an_unknown_package_or_profile_adds_nothing() {
    let mut fixture = Fixture::new();
    let only = fixture.install("only", b"only-bytes");
    profiles::create(&mut fixture.store, &fixture.game, "spare", None).expect("create");

    let error = enable(&mut fixture, "spare", "txn-unknown").expect_err("unknown package");
    assert_eq!(code_of(&error), Some(ErrorCode::PackageNotFound));
    let error = enable(&mut fixture, "nowhere", &only.id).expect_err("unknown profile");
    assert_eq!(code_of(&error), Some(ErrorCode::ProfileNotFound));
    let error = fixture
        .store
        .profile_toggle(&fixture.game, "spare", &only.id, false)
        .expect_err("disable a package that is not in the profile");
    assert_eq!(code_of(&error), Some(ErrorCode::PackageNotFound));
    assert_eq!(members(&fixture, "spare"), []);
}

#[test]
fn a_stopped_enable_leaves_the_package_out_of_the_profile() {
    let mut fixture = Fixture::new();
    let only = fixture.install("only", b"only-bytes");
    create_and_switch(&mut fixture, "spare");
    {
        let _guard = lock_store(&fixture.store).expect("lock");
        let stopped = fixture.store.profile_toggle_with_fault_locked(
            &fixture.game,
            "spare",
            &only.id,
            true,
            Some(Fault::CrashAfter(1)),
        );
        assert!(stopped.is_err(), "the injected stop must fail");
    }

    fixture.store.recover().expect("recover");

    assert_eq!(members(&fixture, "spare"), []);
    assert!(!fixture.path().exists());
    assert_eq!(fixture.pending(), 0);
    enable(&mut fixture, "spare", &only.id).expect("add after recovery");
    assert_eq!(fixture.bytes(), b"only-bytes");
}
