use super::generic_tests::{make_zip, plan as plan_of};
use super::install::Fault;
use super::journal::lock_store;
use super::profile_materialize::{PackageRepair, ToggleAction};
use super::restore_tests::Fixture;
use crate::error::{code_of, ErrorCode};
use crate::planning::InstallPlan;
use crate::state::{link_directory, unlink_directory, Store};
use std::fs;
use std::path::PathBuf;
use tempfile::{tempdir, TempDir};

fn repair(fixture: &mut Fixture, package: &str) -> anyhow::Result<PackageRepair> {
    fixture.store.repair_package(&fixture.game, package, None)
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
                    None,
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

struct TwoFiles {
    dir: TempDir,
    store: Store,
    game: PathBuf,
    package: String,
}

impl TwoFiles {
    fn installed_with(change: impl FnOnce(&mut InstallPlan, PathBuf)) -> Self {
        let dir = tempdir().expect("fixture");
        let game = dir.path().join("game");
        fs::create_dir_all(game.join("data")).expect("game");
        let game = game.canonicalize().expect("canonical game");
        let appdata = dir.path().join("appdata");
        fs::create_dir(&appdata).expect("appdata");
        let archive = dir.path().join("two.zip");
        make_zip(&archive, &[("pack/a.bin", b"one"), ("pack/b.bin", b"two")]);
        let mut proposal = plan_of(&game, &archive);
        change(
            &mut proposal,
            appdata.canonicalize().expect("canonical appdata"),
        );
        let mut store = Store::open(&dir.path().join("state/state.sqlite")).expect("state");
        let package = store
            .install_operations_zip(&game, &archive, &proposal)
            .expect("install")
            .id;
        let cache = store.state_root.join("cache");
        fs::create_dir_all(&cache).expect("cache");
        fs::copy(&archive, cache.join("test-game#two#1.0#0000000.zip")).expect("cache entry");
        Self {
            dir,
            store,
            game,
            package,
        }
    }

    fn repair(&mut self, changed: Option<usize>) -> anyhow::Result<PackageRepair> {
        self.store
            .repair_package(&self.game, &self.package, changed)
    }

    fn stop_after_the_first_file(&mut self) {
        let guard = lock_store(&self.store).expect("lock");
        self.store
            .repair_package_with_fault_locked(
                &self.game,
                &self.package,
                None,
                Some(Fault::CrashAfter(1)),
            )
            .expect_err("the injected stop must fail");
        drop(guard);
        assert_eq!(self.store.recover().expect("recover"), 1);
    }

    fn refused(&mut self, changed: Option<usize>) -> String {
        let error = self.repair(changed).expect_err("refuse");
        assert_eq!(code_of(&error), Some(ErrorCode::ProfileDrift), "{error:#}");
        assert!(self.store.pending().expect("pending").is_empty());
        format!("{error:#}")
    }
}

#[test]
fn a_repair_of_an_owned_folder_records_the_new_folder() {
    let mut fixture = TwoFiles::installed_with(|plan, _| {
        for operation in &mut plan.operations {
            operation.owned_directory = Some("data/mods".into());
        }
    });
    let folder = fixture.game.join("data/mods");
    let identity = |fixture: &TwoFiles| {
        fixture
            .store
            .managed_directory_identity(&fixture.package, "data/mods")
            .expect("identity")
    };
    let installed = identity(&fixture);
    fs::remove_dir_all(&folder).expect("remove the folder");

    fixture.stop_after_the_first_file();
    assert!(!folder.exists());
    assert_eq!(identity(&fixture), installed);

    let repaired = fixture.repair(Some(0)).expect("repair");
    assert_eq!(actions(&repaired), [ToggleAction::Create; 2]);
    assert!(fixture
        .store
        .verified_managed_directory(&fixture.package, "data/mods", &folder));

    for enabled in [false, true] {
        fixture
            .store
            .profile_toggle(&fixture.game, "default", &fixture.package, enabled)
            .expect("toggle");
        fixture.store.recover().expect("prune");
        assert!(folder.is_dir(), "the folder stays with its package");
    }
    fs::write(folder.join("runtime.log"), b"written by the game").expect("runtime file");
    fixture
        .store
        .uninstall(&fixture.game, &fixture.package)
        .expect("uninstall");
    assert!(!folder.exists());
    assert!(fixture.game.join("data").is_dir());
    assert!(fixture
        .store
        .created_directories(&fixture.game)
        .expect("created directories")
        .is_empty());
}

#[test]
fn a_repair_of_the_content_folder_keeps_to_the_recorded_place_and_the_agreed_files() {
    let mut fixture = TwoFiles::installed_with(|plan, appdata| {
        for operation in &mut plan.operations {
            operation.root = "content".into();
            operation.destination = operation.source.replace("pack/", "");
        }
        plan.content_root = Some(appdata.join("Fixture/Mods"));
        plan.content_base = Some(appdata);
    });
    let content = ["appdata", "Fixture", "Mods"]
        .iter()
        .fold(fixture.dir.path().to_owned(), |path, part| path.join(part));
    let read = |name: &str| fs::read(content.join(name)).ok();
    fs::write(content.join("a.bin"), b"edited").expect("edit");
    fs::remove_file(content.join("b.bin")).expect("remove");

    fixture.stop_after_the_first_file();
    assert_eq!(read("a.bin").as_deref(), Some(b"edited".as_slice()));
    assert_eq!(read("b.bin"), None);

    for other in [0, 2] {
        assert!(fixture.refused(Some(other)).contains("1 file(s) changed"));
        assert_eq!(read("a.bin").as_deref(), Some(b"edited".as_slice()));
        assert_eq!(read("b.bin"), None);
    }
    fixture.repair(Some(1)).expect("repair");
    assert_eq!(read("a.bin").as_deref(), Some(b"one".as_slice()));
    assert_eq!(read("b.bin").as_deref(), Some(b"two".as_slice()));

    let outside = fixture.dir.path().join("outside");
    fs::rename(&content, &outside).expect("move the folder");
    assert!(fixture.refused(None).contains("put it back"));
    fs::remove_file(outside.join("a.bin")).expect("remove");
    link_directory(&content, &outside);
    assert!(fixture.refused(None).contains("put it back"));
    assert!(!outside.join("a.bin").exists());
    unlink_directory(&content);
    fs::rename(&outside, &content).expect("move the folder back");
    fixture.repair(None).expect("repair in the recorded place");
    assert_eq!(read("a.bin").as_deref(), Some(b"one".as_slice()));
}
