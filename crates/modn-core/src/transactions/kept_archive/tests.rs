use super::super::restore_tests::{Fixture, SHARED};
use crate::error::{code_of, ErrorCode};
use crate::transactions::ManagedPackage;
use std::fs;

fn install(fixture: &mut Fixture, name: &str, bytes: &[u8]) -> anyhow::Result<ManagedPackage> {
    let archive = fixture.archive(name, bytes);
    let plan = fixture.plan(&archive, SHARED);
    let game = fixture.game.clone();
    let installed =
        fixture
            .store
            .install_operations_zip_with_permissions(&game, &archive, &plan, &[]);
    fs::remove_file(&archive).expect("the user deletes the download");
    installed
}

fn toggle(fixture: &mut Fixture, package: &str, enabled: bool) -> anyhow::Result<()> {
    let game = fixture.game.clone();
    fixture
        .store
        .profile_toggle(&game, "default", package, enabled)
        .map(drop)
}

#[test]
fn a_mod_from_a_file_comes_back_after_a_disable() {
    let mut fixture = Fixture::new();
    let package = install(&mut fixture, "only", b"only-bytes").expect("install");
    toggle(&mut fixture, &package.id, false).expect("disable");
    assert!(!fixture.path().exists());
    toggle(&mut fixture, &package.id, true).expect("enable");
    assert_eq!(fixture.bytes(), b"only-bytes");
}

#[test]
fn a_number_sign_in_the_file_name_does_not_stop_an_enable() {
    let mut fixture = Fixture::new();
    let package = install(&mut fixture, "only #2", b"only-bytes").expect("install");
    toggle(&mut fixture, &package.id, false).expect("disable");
    toggle(&mut fixture, &package.id, true).expect("enable");
    assert_eq!(fixture.bytes(), b"only-bytes");
}

#[test]
fn a_covered_file_comes_back_after_an_uninstall() {
    let mut fixture = Fixture::new();
    install(&mut fixture, "first", b"first-bytes").expect("first");
    let second = install(&mut fixture, "second", b"second-bytes").expect("second");
    let game = fixture.game.clone();
    fixture
        .store
        .uninstall(&game, &second.id)
        .expect("uninstall");
    assert_eq!(fixture.bytes(), b"first-bytes");
}

#[test]
fn a_changed_copy_refuses_and_a_new_install_repairs_it() {
    let mut fixture = Fixture::new();
    let package = install(&mut fixture, "only", b"only-bytes").expect("install");
    toggle(&mut fixture, &package.id, false).expect("disable");
    let copies = || -> Vec<_> {
        fs::read_dir(fixture.cache_root())
            .expect("cache")
            .map(|entry| entry.expect("entry").path())
            .filter(|path| path.extension().is_some_and(|extension| extension == "zip"))
            .collect()
    };
    let copies = copies();
    assert_eq!(copies.len(), 1);
    fs::write(&copies[0], b"changed").expect("change");
    let error = toggle(&mut fixture, &package.id, true).expect_err("changed copy");
    assert_eq!(code_of(&error), Some(ErrorCode::ProfileArchiveMissing));
    assert!(!fixture.path().exists());

    let game = fixture.game.clone();
    fixture
        .store
        .uninstall(&game, &package.id)
        .expect("uninstall");
    let package = install(&mut fixture, "only", b"only-bytes").expect("install again");
    toggle(&mut fixture, &package.id, false).expect("disable");
    toggle(&mut fixture, &package.id, true).expect("enable");
    assert_eq!(fixture.bytes(), b"only-bytes");
}

#[test]
fn an_unwritable_cache_refuses_the_install_and_changes_nothing() {
    let mut fixture = Fixture::new();
    fs::write(fixture.cache_root(), b"a file blocks the folder").expect("block");
    let error = install(&mut fixture, "only", b"only-bytes").expect_err("refused");
    let message = format!("{error:#}");
    assert!(message.contains("cannot keep a copy of"), "{message}");
    assert!(!fixture.path().exists());
    assert_eq!(fixture.pending(), 0);
    let game = fixture.game.clone();
    assert!(fixture.store.installed(&game).expect("list").is_empty());
}
