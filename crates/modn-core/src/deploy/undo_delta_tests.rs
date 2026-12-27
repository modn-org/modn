use super::undo_tests::{deploy, newest, Fixture, GAME_ID};
#[cfg(windows)]
use super::undo_tests::{run, snapshot_names, FIRST_SCRIPT};
use crate::history::HistoryOperation;
use crate::scan::{Diagnostic, IntegrityStatus};
use crate::state::Store;

#[cfg(windows)]
const CREATE_A: &str = "mkdir mods 2>nul\necho a> mods\\a.txt\nexit /b 0";
#[cfg(not(windows))]
const CREATE_A: &str = "mkdir -p mods\nprintf a > mods/a.txt";

#[cfg(windows)]
const CREATE_B: &str = "mkdir mods 2>nul\necho b> mods\\b.txt\nexit /b 0";
#[cfg(not(windows))]
const CREATE_B: &str = "mkdir -p mods\nprintf b > mods/b.txt";

#[cfg(windows)]
const NOOP: &str = "exit /b 0";
#[cfg(not(windows))]
const NOOP: &str = "true";

fn recorded(store: &Store, id: &str) -> HistoryOperation {
    store
        .history(Some(GAME_ID))
        .expect("history")
        .into_iter()
        .find(|operation| operation.id == id)
        .expect("history record")
}

fn generated_paths(store: &Store, fixture: &Fixture) -> Vec<String> {
    let mut paths: Vec<String> = store
        .generated_files(&fixture.installation())
        .expect("generated")
        .into_iter()
        .map(|record| record.relative_path)
        .collect();
    paths.sort();
    paths
}

fn drift(store: &Store, fixture: &Fixture) -> Vec<Diagnostic> {
    let installation = fixture.installation();
    let roots = crate::integrity::FileRoots {
        game: &installation,
        content: None,
        content_unavailable: IntegrityStatus::Missing,
    };
    let checks = crate::inventory::generated::checks(store, &installation, &roots)
        .expect("generated checks");
    crate::inventory::generated::drift_diagnostics(&checks)
}

#[test]
fn undo_keeps_a_disjoint_deploys_generated_file() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let first = deploy(&fixture, &mut store, CREATE_A);
    let second = deploy(&fixture, &mut store, CREATE_B);

    store
        .undo_deploy(&recorded(&store, &first.operation_id))
        .expect("undo the first deploy");

    assert_eq!(generated_paths(&store, &fixture), ["mods/b.txt"]);
    assert!(fixture.installation().join("mods/b.txt").exists());
    assert!(drift(&store, &fixture).is_empty());

    store
        .undo_deploy(&recorded(&store, &second.operation_id))
        .expect("undo the second deploy");

    assert!(generated_paths(&store, &fixture).is_empty());
    assert!(!fixture.installation().join("mods/b.txt").exists());
    assert!(drift(&store, &fixture).is_empty());
}

#[test]
fn undo_after_a_noop_deploy_keeps_generated_files_accurate() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let first = deploy(&fixture, &mut store, CREATE_A);
    let second = deploy(&fixture, &mut store, NOOP);
    assert!(second.changed.is_empty());

    store
        .undo_deploy(&recorded(&store, &first.operation_id))
        .expect("undo the creating deploy");

    assert!(generated_paths(&store, &fixture).is_empty());
    assert!(drift(&store, &fixture).is_empty());

    store
        .undo_deploy(&recorded(&store, &second.operation_id))
        .expect("undo the no-op deploy");

    assert!(generated_paths(&store, &fixture).is_empty());
    assert!(drift(&store, &fixture).is_empty());
}

#[test]
fn undo_of_an_undo_keeps_both_disjoint_generated_files() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    deploy(&fixture, &mut store, CREATE_A);
    let second = deploy(&fixture, &mut store, CREATE_B);
    store
        .undo_deploy(&recorded(&store, &second.operation_id))
        .expect("undo the second deploy");
    assert_eq!(generated_paths(&store, &fixture), ["mods/a.txt"]);
    let undo = newest(&store);

    store.undo_deploy(&undo).expect("undo the undo");

    assert_eq!(
        generated_paths(&store, &fixture),
        ["mods/a.txt", "mods/b.txt"]
    );
    assert!(fixture.installation().join("mods/a.txt").exists());
    assert!(fixture.installation().join("mods/b.txt").exists());
    assert!(drift(&store, &fixture).is_empty());
}

#[cfg(windows)]
#[test]
fn a_failed_prune_does_not_fail_the_committed_deploy() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    fixture.install_tool(FIRST_SCRIPT);
    let mut results = Vec::new();
    for _ in 0..3 {
        results.push(run(&fixture, &mut store).expect("deploy"));
    }
    let oldest = store.state_root.join(&results[0].operation_id);
    use std::os::windows::fs::OpenOptionsExt;
    let locked = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0x1 | 0x2)
        .open(oldest.join("manifest.json"))
        .expect("lock manifest");

    let fourth = run(&fixture, &mut store).expect("a prune failure is best effort");

    assert!(oldest.is_dir());
    let history = store.history(Some(GAME_ID)).expect("history");
    assert_eq!(history.len(), 4);
    assert_eq!(history[0].id, fourth.operation_id);
    assert_eq!(
        store
            .generated_files(&fixture.installation())
            .expect("generated")
            .len(),
        1
    );
    assert_eq!(snapshot_names(&store).len(), 4);
    drop(locked);
}
