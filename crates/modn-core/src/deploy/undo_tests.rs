//! Preview, undo and crash-recovery tests for a committed deploy.

use super::manifest::{DeployChangeAction, DeployFileChange};
use super::snapshot;
use super::{run_deploy_default, DeployResult};
use crate::error::{code_of, ErrorCode};
use crate::history::{HistoryFile, HistoryKind, HistoryOperation, HistoryPackage};
use crate::manager_roots::ManagerRoots;
use crate::state::generated::PendingDeployRecord;
use crate::state::Store;
use crate::transactions::conflict;
use anyhow::Result;
use rusqlite::params;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

pub(super) const GAME_ID: &str = "deploy-game";
pub(super) const OUTPUTS: [&str; 1] = ["mods"];

pub(super) struct Fixture {
    temp: TempDir,
    module: PathBuf,
    game: PathBuf,
    profile: PathBuf,
}

impl Fixture {
    pub(super) fn new() -> Self {
        let temp = tempfile::tempdir().expect("fixture");
        let module = temp.path().join("module");
        fs::create_dir_all(&module).expect("module directory");
        fs::write(
            module.join("module.json"),
            serde_json::to_vec(&json!({
                "game_id": GAME_ID,
                "version": "0.1.0",
                "api_version": 3,
                "entrypoint": "module.lua",
                "deploy": {
                    "tool": "tools/redMod.exe", "args": tool_args(), "outputs": OUTPUTS,
                    "timeout_seconds": 60,
                },
            }))
            .expect("manifest JSON"),
        )
        .expect("manifest");
        fs::write(
            module.join("module.lua"),
            r#"return {
    game_id = "deploy-game",
    api_version = mods_host.api_version,
    marker = "Game.exe",
    validate = function() return true end,
}"#,
        )
        .expect("script");
        let game = temp.path().join("game");
        fs::create_dir_all(&game).expect("game directory");
        fs::write(game.join("Game.exe"), b"fixture").expect("game marker");
        let profile = temp.path().join("profile");
        fs::create_dir_all(&profile).expect("profile");
        Self {
            temp,
            module,
            game,
            profile,
        }
    }

    pub(super) fn roots(&self) -> ManagerRoots {
        ManagerRoots::new(self.temp.path(), Some(&self.profile))
            .with_development_modules(Some(self.module.clone()))
    }

    pub(super) fn store(&self) -> Store {
        Store::open(&self.profile.join("state.sqlite")).expect("state store")
    }

    pub(super) fn installation(&self) -> PathBuf {
        self.game.canonicalize().expect("canonical installation")
    }

    pub(super) fn install_tool(&self, script: &str) {
        let tool = self.game.join("tools/redMod.exe");
        fs::create_dir_all(tool.parent().expect("tool parent")).expect("tools directory");
        #[cfg(windows)]
        {
            let system = std::env::var_os("SystemRoot")
                .map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from);
            fs::copy(system.join("System32").join("cmd.exe"), &tool).expect("cmd.exe");
            fs::write(
                self.game.join("deploy.cmd"),
                format!("@echo off\r\n{script}\r\n"),
            )
            .expect("deploy script");
        }
        #[cfg(not(windows))]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::write(&tool, format!("#!/bin/sh\nset -e\n{script}\n")).expect("deploy script");
            fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).expect("mode");
        }
    }

    pub(super) fn write(&self, relative: &str, contents: &[u8]) {
        let path = self.game.join(relative);
        fs::create_dir_all(path.parent().expect("parent")).expect("parent");
        fs::write(path, contents).expect("fixture file");
    }

    pub(super) fn read(&self, relative: &str) -> Vec<u8> {
        fs::read(self.game.join(relative)).expect("fixture read")
    }
}

#[cfg(windows)]
fn tool_args() -> Value {
    json!(["/C", ".\\deploy.cmd"])
}

#[cfg(not(windows))]
fn tool_args() -> Value {
    json!([])
}

#[cfg(windows)]
pub(super) const FIRST_SCRIPT: &str = "mkdir mods 2>nul\necho one> mods\\one.txt\nexit /b 0";
#[cfg(not(windows))]
pub(super) const FIRST_SCRIPT: &str = "mkdir -p mods\nprintf one > mods/one.txt";

#[cfg(windows)]
const SECOND_SCRIPT: &str = "echo changed> mods\\one.txt\necho two> mods\\two.txt\nexit /b 0";
#[cfg(not(windows))]
const SECOND_SCRIPT: &str = "printf changed > mods/one.txt\nprintf two > mods/two.txt";

pub(super) fn run(fixture: &Fixture, store: &Store) -> Result<DeployResult> {
    run_deploy_default(&fixture.roots(), store, GAME_ID, &fixture.game, None)
}

pub(super) fn code(error: &anyhow::Error) -> ErrorCode {
    code_of(error).expect("coded error")
}

pub(super) fn assert_change(changes: &[DeployFileChange], path: &str, action: DeployChangeAction) {
    assert!(
        changes
            .iter()
            .any(|change| change.path == path && change.action == action),
        "{path} is not {action:?}"
    );
}

pub(super) fn snapshot_names(store: &Store) -> Vec<String> {
    let mut names = Vec::new();
    for entry in fs::read_dir(&store.state_root).expect("state root") {
        let entry = entry.expect("entry");
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("deploy-") && entry.file_type().expect("type").is_dir() {
            names.push(name);
        }
    }
    names.sort();
    names
}

pub(super) fn pending_count(store: &Store) -> i64 {
    store
        .connection
        .query_row(
            "SELECT (SELECT COUNT(*) FROM pending_transactions)
                 + (SELECT COUNT(*) FROM pending_deploys)",
            [],
            |row| row.get(0),
        )
        .expect("pending count")
}

/// Two deploys whose second one replaces one file and creates another.
pub(super) fn deploy(fixture: &Fixture, store: &Store, script: &str) -> DeployResult {
    fixture.install_tool(script);
    run(fixture, store).expect("deploy")
}

pub(super) fn newest(store: &Store) -> HistoryOperation {
    store
        .history(Some(GAME_ID))
        .expect("history")
        .into_iter()
        .next()
        .expect("one history record")
}

#[test]
fn preview_reports_the_undo_without_writing() {
    let fixture = Fixture::new();
    let store = fixture.store();
    deploy(&fixture, &store, FIRST_SCRIPT);
    let second = deploy(&fixture, &store, SECOND_SCRIPT);
    let target = newest(&store);
    let names = snapshot_names(&store);
    let generated = store
        .generated_files(&fixture.installation())
        .expect("generated");
    let history = store.history(Some(GAME_ID)).expect("history").len();
    let one = fixture.read("mods/one.txt");
    let two = fixture.read("mods/two.txt");

    let plan = store.preview_undo_deploy(&target).expect("preview");

    assert_eq!(plan.target_id, second.operation_id);
    assert_eq!(plan.game_id, GAME_ID);
    assert_eq!(plan.installation, fixture.installation());
    assert_eq!(plan.changes.len(), 2);
    assert_change(&plan.changes, "mods/one.txt", DeployChangeAction::Replaced);
    assert_change(&plan.changes, "mods/two.txt", DeployChangeAction::Deleted);
    assert_eq!(fixture.read("mods/one.txt"), one);
    assert_eq!(fixture.read("mods/two.txt"), two);
    assert_eq!(snapshot_names(&store), names);
    assert_eq!(
        store
            .generated_files(&fixture.installation())
            .expect("generated"),
        generated
    );
    assert_eq!(
        store.history(Some(GAME_ID)).expect("history").len(),
        history
    );
    assert_eq!(pending_count(&store), 0);
}

#[test]
fn undo_restores_pre_deploy_bytes_generated_files_and_history() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    deploy(&fixture, &store, FIRST_SCRIPT);
    let generated = store
        .generated_files(&fixture.installation())
        .expect("generated");
    let before = fixture.read("mods/one.txt");
    deploy(&fixture, &store, SECOND_SCRIPT);
    let second = newest(&store);

    let changed = store.undo_deploy(&second).expect("undo");

    assert_change(&changed, "mods/two.txt", DeployChangeAction::Deleted);
    assert_change(&changed, "mods/one.txt", DeployChangeAction::Replaced);
    assert_eq!(fixture.read("mods/one.txt"), before);
    assert!(!fixture.game.join("mods/two.txt").exists());
    assert_eq!(
        store
            .generated_files(&fixture.installation())
            .expect("generated"),
        generated
    );
    let history = store.history(Some(GAME_ID)).expect("history");
    assert_eq!(history.len(), 3);
    assert_eq!(history[0].kind, HistoryKind::Deploy);
    assert_eq!(history[0].undoes.as_deref(), Some(second.id.as_str()));
    assert_eq!(history[0].packages.len(), 1);
    assert_eq!(history[0].packages[0].mod_id, "deploy");
    assert_eq!(history[0].packages[0].files.len(), 2);
    assert_eq!(store.committed_operation_id(), Some(history[0].id.as_str()));
    assert_eq!(pending_count(&store), 0);
    assert!(store.state_root.join(&history[0].id).is_dir());
    assert_eq!(snapshot_names(&store).len(), 3);
    assert_eq!(history[1].id, second.id);
}

#[test]
fn undo_can_be_undone() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    deploy(&fixture, &store, FIRST_SCRIPT);
    deploy(&fixture, &store, SECOND_SCRIPT);
    let generated = store
        .generated_files(&fixture.installation())
        .expect("generated");
    let one = fixture.read("mods/one.txt");
    let two = fixture.read("mods/two.txt");
    let second = newest(&store);
    store.undo_deploy(&second).expect("undo");
    let undo = newest(&store);
    assert_eq!(undo.undoes.as_deref(), Some(second.id.as_str()));

    let plan = store
        .preview_undo_deploy(&undo)
        .expect("preview undo of undo");
    assert_change(&plan.changes, "mods/two.txt", DeployChangeAction::Created);
    let changed = store.undo_deploy(&undo).expect("undo of undo");

    assert_change(&changed, "mods/two.txt", DeployChangeAction::Created);
    assert_eq!(fixture.read("mods/one.txt"), one);
    assert_eq!(fixture.read("mods/two.txt"), two);
    let history = store.history(Some(GAME_ID)).expect("history");
    assert_eq!(history.len(), 4);
    assert_eq!(history[0].kind, HistoryKind::Deploy);
    assert_eq!(history[0].undoes.as_deref(), Some(undo.id.as_str()));
    assert_eq!(
        store
            .generated_files(&fixture.installation())
            .expect("generated"),
        generated
    );
}

#[test]
fn pruned_snapshot_refuses_both_preview_and_undo() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    fixture.install_tool(FIRST_SCRIPT);
    let mut results = Vec::new();
    for _ in 0..4 {
        results.push(run(&fixture, &store).expect("deploy"));
    }
    let oldest = results[0].operation_id.clone();
    let history = store.history(Some(GAME_ID)).expect("history");
    let target = history.last().expect("oldest record").clone();
    assert_eq!(target.id, oldest);
    let names = snapshot_names(&store);
    assert_eq!(names.len(), 3);
    assert!(!names.contains(&oldest));

    let error = store.preview_undo_deploy(&target).expect_err("preview");
    assert_eq!(code(&error), ErrorCode::DeploySnapshotMissing);
    let error = store.undo_deploy(&target).expect_err("undo");
    assert_eq!(code(&error), ErrorCode::DeploySnapshotMissing);
    assert_eq!(snapshot_names(&store), names);
    assert_eq!(pending_count(&store), 0);
    assert_eq!(store.history(Some(GAME_ID)).expect("history").len(), 4);
}

#[test]
fn external_edit_refuses_before_any_write() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    fixture.install_tool(FIRST_SCRIPT);
    run(&fixture, &store).expect("deploy");
    let target = newest(&store);
    fixture.write("mods/one.txt", b"mine");
    let names = snapshot_names(&store);

    let error = store.preview_undo_deploy(&target).expect_err("preview");
    assert_eq!(code(&error), ErrorCode::UndoConflict);
    let error = store.undo_deploy(&target).expect_err("undo");
    assert_eq!(code(&error), ErrorCode::UndoConflict);

    assert_eq!(fixture.read("mods/one.txt"), b"mine");
    assert_eq!(snapshot_names(&store), names);
    assert_eq!(pending_count(&store), 0);
    assert_eq!(store.history(Some(GAME_ID)).expect("history").len(), 1);
}

#[test]
fn second_undo_of_the_same_deploy_refuses() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    fixture.install_tool(FIRST_SCRIPT);
    run(&fixture, &store).expect("deploy");
    let target = newest(&store);
    store.undo_deploy(&target).expect("undo");
    let names = snapshot_names(&store);

    let error = store.undo_deploy(&target).expect_err("second undo");

    assert_eq!(code(&error), ErrorCode::UndoConflict);
    assert_eq!(snapshot_names(&store), names);
    assert_eq!(pending_count(&store), 0);
    assert_eq!(store.history(Some(GAME_ID)).expect("history").len(), 2);
}

#[test]
fn a_later_operation_on_the_same_file_conflicts() {
    let target = operation("deploy-one", HistoryKind::Deploy, "mods/one.txt", None);
    let undo = operation(
        "deploy-two",
        HistoryKind::Deploy,
        "mods/one.txt",
        Some("deploy-one"),
    );
    let found = conflict(&[undo, target.clone()], &target).expect("conflict");
    assert_eq!(found.operation_id, "deploy-two");
    assert_eq!(found.kind, HistoryKind::Deploy);
    assert_eq!(found.reason, "changed the same files");

    let install = operation("install-three", HistoryKind::Install, "mods/one.txt", None);
    let found = conflict(&[install, target.clone()], &target).expect("conflict");
    assert_eq!(found.operation_id, "install-three");
    assert_eq!(found.kind, HistoryKind::Install);
}

fn operation(id: &str, kind: HistoryKind, path: &str, undoes: Option<&str>) -> HistoryOperation {
    HistoryOperation {
        id: id.to_owned(),
        kind,
        game_id: GAME_ID.to_owned(),
        installation: PathBuf::from("C:/fixture/game"),
        recorded_at: String::new(),
        packages: vec![HistoryPackage {
            mod_id: "deploy".to_owned(),
            package_id_before: None,
            package_id_after: None,
            release_before: None,
            release_after: None,
            files: vec![HistoryFile {
                root: "game".to_owned(),
                destination: path.to_owned(),
                digest_before: None,
                digest_after: Some("abc".to_owned()),
            }],
        }],
        undoes: undoes.map(str::to_owned),
    }
}

fn crashed_snapshot(store: &Store, installation: &Path) -> PathBuf {
    let outputs: Vec<String> = OUTPUTS.iter().map(|output| (*output).to_owned()).collect();
    let generated = store.generated_files(installation).expect("generated");
    let dir = snapshot::take(
        &store.state_root,
        "",
        GAME_ID,
        installation,
        &outputs,
        generated,
    )
    .expect("take snapshot");
    snapshot::adopt_directory_id(&dir).expect("snapshot id");
    dir
}

fn record_pending(store: &Store, action: &str, dir: &Path, installation: &Path) {
    let id = dir
        .file_name()
        .expect("snapshot name")
        .to_string_lossy()
        .into_owned();
    store
        .connection
        .execute(
            "INSERT INTO pending_transactions
                 (id, action, status, game_path, package_id, archive_blake3)
             VALUES (?1, ?2, 'pending', ?3, 'deploy', NULL)",
            params![id, action, installation.to_string_lossy().as_ref()],
        )
        .expect("pending transaction");
    let outputs: Vec<String> = OUTPUTS.iter().map(|output| (*output).to_owned()).collect();
    store
        .insert_pending_deploy(&PendingDeployRecord {
            transaction_id: id.clone(),
            snapshot: id,
            tool: "undo".to_owned(),
            args: Vec::new(),
            outputs,
        })
        .expect("pending deploy");
}

#[test]
fn recover_rolls_back_a_crashed_deploy() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let installation = fixture.installation();
    fixture.write("mods/keep.txt", b"before");
    let dir = crashed_snapshot(&store, &installation);
    record_pending(&store, "deploy", &dir, &installation);
    fixture.write("mods/keep.txt", b"after");
    fixture.write("mods/half.txt", b"half");

    let recovered = store.recover().expect("recover");

    assert!(recovered >= 1);
    assert_eq!(fixture.read("mods/keep.txt"), b"before");
    assert!(!fixture.game.join("mods/half.txt").exists());
    assert!(!dir.exists());
    assert_eq!(pending_count(&store), 0);
}

#[test]
fn recover_rolls_back_a_crashed_undo() {
    let fixture = Fixture::new();
    let mut store = fixture.store();
    let installation = fixture.installation();
    fixture.write("mods/keep.txt", b"after");
    fixture.write("mods/half.txt", b"half");
    let dir = crashed_snapshot(&store, &installation);
    record_pending(&store, "deploy_restore", &dir, &installation);
    fixture.write("mods/keep.txt", b"before");
    fs::remove_file(fixture.game.join("mods/half.txt")).expect("remove half");

    let recovered = store.recover().expect("recover");

    assert!(recovered >= 1);
    assert_eq!(fixture.read("mods/keep.txt"), b"after");
    assert_eq!(fixture.read("mods/half.txt"), b"half");
    assert!(!dir.exists());
    assert_eq!(pending_count(&store), 0);
}
