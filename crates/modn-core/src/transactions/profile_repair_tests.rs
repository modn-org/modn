use super::install::Fault;
use super::journal::lock_store;
use super::profile_materialize::{PackageRepair, ToggleAction};
use super::restore_tests::Fixture;
use crate::error::{code_of, ErrorCode};
use std::fs;

fn repair(fixture: &mut Fixture, package: &str) -> anyhow::Result<PackageRepair> {
    fixture.store.repair_package(&fixture.game, package)
}

fn actions(report: &PackageRepair) -> Vec<ToggleAction> {
    report.changes.iter().map(|change| change.action).collect()
}

fn winner_rows(fixture: &Fixture) -> Vec<(String, String, String, String)> {
    fixture
        .store
        .connection
        .prepare("SELECT relative_path, package_id, blake3, profile_id FROM managed_files")
        .expect("query")
        .query_map([], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .expect("rows")
        .collect::<Result<_, _>>()
        .expect("winners")
}

#[test]
fn a_repair_writes_only_the_missing_and_the_changed_files() {
    let mut fixture = Fixture::new();
    let first = fixture.install("first", b"first-bytes");
    let second = fixture.install("second", b"second-bytes");
    let rows = winner_rows(&fixture);

    assert!(repair(&mut fixture, &second.id)
        .expect("intact")
        .changes
        .is_empty());

    fs::write(fixture.path(), b"edited").expect("edit");
    let plan = fixture
        .store
        .plan_package_repair(&fixture.game, &second.id)
        .expect("plan");
    assert_eq!(actions(&plan), [ToggleAction::Replace]);
    assert_eq!(fixture.bytes(), b"edited", "a plan writes nothing");
    let covered = repair(&mut fixture, &first.id).expect("covered package");
    assert!(covered.changes.is_empty());
    assert_eq!(fixture.bytes(), b"edited");
    assert_eq!(repair(&mut fixture, &second.id).expect("changed"), plan);
    assert_eq!(fixture.bytes(), b"second-bytes");

    let folder = fixture.path().parent().expect("folder").to_owned();
    fs::remove_dir_all(&folder).expect("remove the folder of the file");
    let created = repair(&mut fixture, &second.id).expect("missing");
    assert_eq!(actions(&created), [ToggleAction::Create]);
    assert_eq!(fixture.bytes(), b"second-bytes");
    assert_eq!(winner_rows(&fixture), rows);
    assert_eq!(fixture.pending(), 0);

    fixture
        .store
        .uninstall(&fixture.game.clone(), &second.id)
        .expect("uninstall");
    assert_eq!(fixture.bytes(), b"first-bytes");
    fixture
        .store
        .uninstall(&fixture.game.clone(), &first.id)
        .expect("uninstall");
    assert!(
        !folder.exists(),
        "the folder that the repair made goes away"
    );
}

#[test]
fn a_stopped_repair_brings_back_what_was_on_disk() {
    for edited in [true, false] {
        let mut fixture = Fixture::new();
        let only = fixture.install("only", b"only-bytes");
        if edited {
            fs::write(fixture.path(), b"edited by the user").expect("edit");
        } else {
            fs::remove_file(fixture.path()).expect("remove");
        }
        {
            let _guard = lock_store(&fixture.store).expect("lock");
            fixture
                .store
                .repair_package_with_fault_locked(
                    &fixture.game,
                    &only.id,
                    Some(Fault::CrashAfter(1)),
                )
                .expect_err("the injected stop must fail");
        }
        assert_eq!(fixture.bytes(), b"only-bytes");

        assert_eq!(fixture.store.recover().expect("recover"), 1);

        if edited {
            assert_eq!(fixture.bytes(), b"edited by the user");
        } else {
            assert!(!fixture.path().exists());
        }
        assert_eq!(fixture.winner(), Some(only.id.clone()));
        repair(&mut fixture, &only.id).expect("repair after recovery");
        assert_eq!(fixture.bytes(), b"only-bytes");
    }
}

#[test]
fn a_repair_without_an_archive_or_a_file_place_refuses_without_change() {
    let mut fixture = Fixture::new();
    let only = fixture.install("only", b"only-bytes");
    let refused = |fixture: &mut Fixture, package: &str, code: ErrorCode| {
        let error = repair(fixture, package).expect_err("refuse");
        assert_eq!(code_of(&error), Some(code), "{error:#}");
        assert_eq!(fixture.pending(), 0);
    };
    refused(&mut fixture, "txn-unknown", ErrorCode::PackageNotFound);

    fs::remove_file(fixture.path()).expect("remove");
    fs::create_dir(fixture.path()).expect("directory in the place of the file");
    refused(&mut fixture, &only.id, ErrorCode::ProfileDrift);
    assert!(fixture.path().is_dir());

    fs::remove_dir(fixture.path()).expect("remove the directory");
    fs::write(fixture.path(), b"edited").expect("edit");
    fs::remove_dir_all(fixture.store.state_root.join("cache")).expect("remove cache");
    refused(&mut fixture, &only.id, ErrorCode::ProfileArchiveMissing);
    assert_eq!(fixture.bytes(), b"edited");
}
