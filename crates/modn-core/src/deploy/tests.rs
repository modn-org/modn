use super::manifest::DeployChangeAction;
use super::snapshot::load_manifest;
use super::{plan_deploy, run_deploy, DeployResult};
use crate::error::{code_of, ErrorCode};
use crate::manager_roots::ManagerRoots;
use crate::progress::OperationControl;
use crate::state::Store;
use anyhow::Result;
use rusqlite::params;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;
use tempfile::TempDir;

const GAME_ID: &str = "deploy-game";

struct Fixture {
    temp: TempDir,
    module: PathBuf,
    game: PathBuf,
    profile: PathBuf,
}

impl Fixture {
    fn with_manifest(manifest: Value) -> Self {
        let temp = tempfile::tempdir().expect("fixture");
        let module = temp.path().join("module");
        fs::create_dir_all(&module).expect("module directory");
        fs::write(
            module.join("module.json"),
            serde_json::to_vec(&manifest).expect("manifest JSON"),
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

    fn new(deploy: Value) -> Self {
        Self::with_manifest(json!({
            "game_id": GAME_ID,
            "version": "0.1.0",
            "api_version": 3,
            "entrypoint": "module.lua",
            "deploy": deploy,
        }))
    }

    fn roots(&self) -> ManagerRoots {
        ManagerRoots::new(self.temp.path(), Some(&self.profile))
            .with_development_modules(Some(self.module.clone()))
    }

    fn store(&self) -> Store {
        Store::open(&self.profile.join("state.sqlite")).expect("state store")
    }

    fn installation(&self) -> PathBuf {
        self.game.canonicalize().expect("canonical installation")
    }

    fn install_tool(&self, script: &str) {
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

    fn write(&self, relative: &str, contents: &[u8]) {
        let path = self.game.join(relative);
        fs::create_dir_all(path.parent().expect("parent")).expect("parent");
        fs::write(path, contents).expect("fixture file");
    }
}

fn tool_args() -> Value {
    #[cfg(windows)]
    {
        json!(["/C", ".\\deploy.cmd"])
    }
    #[cfg(not(windows))]
    {
        json!([])
    }
}

fn deploy(outputs: &[&str], timeout_seconds: u64) -> Value {
    json!({
        "tool": "tools/redMod.exe",
        "args": tool_args(),
        "outputs": outputs,
        "timeout_seconds": timeout_seconds,
    })
}

fn run(fixture: &Fixture, store: &mut Store) -> Result<DeployResult> {
    super::run_deploy_default(&fixture.roots(), store, GAME_ID, &fixture.game, None)
}

fn code(error: &anyhow::Error) -> ErrorCode {
    code_of(error).expect("coded error")
}

fn snapshot_names(store: &Store) -> Vec<String> {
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

fn pending_count(store: &Store) -> i64 {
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

#[test]
fn refuses_a_module_without_deploy() {
    let fixture = Fixture::with_manifest(json!({
        "game_id": GAME_ID,
        "version": "0.1.0",
        "api_version": 3,
        "entrypoint": "module.lua",
    }));

    let error = plan_deploy(&fixture.roots(), None, GAME_ID, &fixture.game, None)
        .expect_err("no deploy tool");

    assert_eq!(code(&error), ErrorCode::DeployUnsupported);
}

#[test]
fn refuses_a_missing_tool() {
    let fixture = Fixture::new(deploy(&["mods"], 60));

    let error = plan_deploy(&fixture.roots(), None, GAME_ID, &fixture.game, None)
        .expect_err("missing tool");

    assert_eq!(code(&error), ErrorCode::DeployToolUnsafe);
}

#[test]
fn refuses_a_tool_that_resolves_outside_the_installation() {
    let fixture = Fixture::new(json!({
        "tool": "linked/redMod.exe",
        "args": tool_args(),
        "outputs": ["mods"],
    }));
    let outside = fixture.temp.path().join("outside");
    fs::create_dir_all(&outside).expect("outside");
    fs::write(outside.join("redMod.exe"), b"fixture").expect("outside tool");
    let link = fixture.game.join("linked");
    crate::state::link_directory(&link, &outside);

    let result = plan_deploy(&fixture.roots(), None, GAME_ID, &fixture.game, None);
    crate::state::unlink_directory(&link);

    let error = result.expect_err("outside tool");
    assert_eq!(code(&error), ErrorCode::DeployToolUnsafe);
}

#[cfg(unix)]
#[test]
fn refuses_a_linked_tool_file() {
    let fixture = Fixture::new(deploy(&["mods"], 60));
    let outside = fixture.temp.path().join("outside-redMod.exe");
    fs::write(&outside, b"fixture").expect("outside tool");
    fs::create_dir_all(fixture.game.join("tools")).expect("tools directory");
    std::os::unix::fs::symlink(&outside, fixture.game.join("tools/redMod.exe"))
        .expect("tool symlink");

    let error =
        plan_deploy(&fixture.roots(), None, GAME_ID, &fixture.game, None).expect_err("linked tool");

    assert_eq!(code(&error), ErrorCode::DeployToolUnsafe);
}

#[test]
fn refuses_an_out_of_range_timeout() {
    let fixture = Fixture::new(deploy(&["mods"], 60));
    fixture.install_tool("exit 0");

    for timeout in [Some(0), Some(61)] {
        let error = plan_deploy(&fixture.roots(), None, GAME_ID, &fixture.game, timeout)
            .expect_err("bad timeout");
        assert_eq!(code(&error), ErrorCode::DeployFailed, "{timeout:?}");
    }
}

#[test]
fn dry_run_reads_existing_outputs_without_writing() {
    let fixture = Fixture::new(deploy(&["mods", "r6/cache/modded"], 60));
    fixture.install_tool("exit 0");
    fixture.write("mods/keep.txt", b"keep");
    fixture.write("r6/cache/modded/old.bin", b"old");
    let store = fixture.store();
    let installation = fixture.installation();

    let plan = plan_deploy(&fixture.roots(), Some(&store), GAME_ID, &fixture.game, None)
        .expect("dry-run plan");

    assert_eq!(plan.existing.len(), 2);
    assert_eq!(plan.existing[0].path, "mods");
    assert_eq!(plan.existing[0].files, 1);
    assert_eq!(plan.existing[0].bytes, 4);
    assert_eq!(plan.existing[1].path, "r6/cache/modded");
    assert_eq!(plan.existing[1].files, 1);
    assert_eq!(plan.existing[1].bytes, 3);
    assert_eq!(plan.timeout_seconds, 60);
    assert_eq!(plan.tool_path, installation.join("tools/redMod.exe"));
    assert!(store
        .generated_files(&installation)
        .expect("generated")
        .is_empty());
    assert_eq!(pending_count(&store), 0);
    assert!(store.history(Some(GAME_ID)).expect("history").is_empty());
    assert!(snapshot_names(&store).is_empty());
    assert_eq!(
        fs::read_to_string(fixture.game.join("mods/keep.txt")).expect("keep"),
        "keep"
    );
}

#[test]
fn refuses_a_link_inside_a_declared_output() {
    let fixture = Fixture::new(deploy(&["mods"], 60));
    fixture.install_tool("exit 0");
    fixture.write("mods/real.txt", b"real");
    let outside = fixture.temp.path().join("outside");
    fs::create_dir_all(&outside).expect("outside");
    let link = fixture.game.join("mods").join("linked");
    crate::state::link_directory(&link, &outside);

    let result = plan_deploy(&fixture.roots(), None, GAME_ID, &fixture.game, None);
    crate::state::unlink_directory(&link);

    let error = result.expect_err("linked output entry");
    assert_eq!(code(&error), ErrorCode::DeployOutputUnsafe);
}

#[cfg(windows)]
const SUCCESS_SCRIPT: &str = "mkdir mods 2>nul\nmkdir r6\\cache\\modded 2>nul\n\
                              echo hello> mods\\one.txt\necho world> r6\\cache\\modded\\two.txt\n\
                              exit /b 0";
#[cfg(not(windows))]
const SUCCESS_SCRIPT: &str = "mkdir -p mods r6/cache/modded\nprintf hello > mods/one.txt\n\
                              printf world > r6/cache/modded/two.txt";

#[test]
fn successful_deploy_records_generated_files_and_history() {
    let fixture = Fixture::new(deploy(&["mods", "r6/cache/modded"], 60));
    fixture.install_tool(SUCCESS_SCRIPT);
    let mut store = fixture.store();
    let installation = fixture.installation();

    let result = run(&fixture, &mut store).expect("deploy");

    assert_eq!(result.exit.code, Some(0));
    assert_eq!(result.changed.len(), 2);
    assert!(result
        .changed
        .iter()
        .all(|change| change.action == DeployChangeAction::Created));
    assert_eq!(result.snapshot_files, 0);
    assert!(fixture.game.join("mods/one.txt").is_file());
    assert!(fixture.game.join("r6/cache/modded/two.txt").is_file());
    assert_eq!(pending_count(&store), 0);

    let generated = store.generated_files(&installation).expect("generated");
    assert_eq!(generated.len(), 2);
    assert!(generated
        .iter()
        .all(|record| record.deploy_id == result.operation_id));

    let history = store.history(Some(GAME_ID)).expect("history");
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].kind, crate::history::HistoryKind::Deploy);
    assert_eq!(history[0].packages.len(), 1);
    assert_eq!(history[0].packages[0].mod_id, "deploy");
    assert_eq!(history[0].packages[0].files.len(), 2);

    let snapshot = store.state_root.join(&result.operation_id);
    let manifest = load_manifest(&snapshot).expect("manifest");
    assert_eq!(manifest.id, result.operation_id);
    assert_eq!(manifest.changed.expect("committed diff").len(), 2);
}

#[test]
fn non_zero_exit_restores_outputs_and_clears_pending() {
    let fixture = Fixture::new(deploy(&["mods"], 60));
    fixture.write("mods/keep.txt", b"before");
    #[cfg(windows)]
    let script = "echo broken> mods\\broken.txt\necho boom 1>&2\nexit /b 3";
    #[cfg(not(windows))]
    let script = "printf broken > mods/broken.txt\necho boom >&2\nexit 3";
    fixture.install_tool(script);
    let mut store = fixture.store();

    let error = run(&fixture, &mut store).expect_err("non-zero exit");

    assert_eq!(code(&error), ErrorCode::DeployFailed);
    let message = format!("{error:#}");
    assert!(message.contains("exited with code 3"), "{message}");
    assert!(message.contains("restored 1 file"), "{message}");
    assert_eq!(
        fs::read_to_string(fixture.game.join("mods/keep.txt")).expect("keep"),
        "before"
    );
    assert!(!fixture.game.join("mods/broken.txt").exists());
    assert_eq!(pending_count(&store), 0);
    assert!(snapshot_names(&store).is_empty());
}

#[test]
fn timeout_restores_outputs_and_clears_pending() {
    let fixture = Fixture::new(deploy(&["mods"], 1));
    fixture.write("mods/keep.txt", b"before");
    #[cfg(windows)]
    let script = "echo late> mods\\late.txt\nping -n 30 127.0.0.1 >nul";
    #[cfg(not(windows))]
    let script = "printf late > mods/late.txt\nsleep 30";
    fixture.install_tool(script);
    let mut store = fixture.store();

    let error = run(&fixture, &mut store).expect_err("timeout");

    assert_eq!(code(&error), ErrorCode::DeployFailed);
    let message = format!("{error:#}");
    assert!(message.contains("timed out after 1 seconds"), "{message}");
    assert_eq!(
        fs::read_to_string(fixture.game.join("mods/keep.txt")).expect("keep"),
        "before"
    );
    assert!(!fixture.game.join("mods/late.txt").exists());
    assert_eq!(pending_count(&store), 0);
    assert!(snapshot_names(&store).is_empty());
}

#[test]
fn cancellation_stops_the_child_and_restores_outputs() {
    let fixture = Fixture::new(deploy(&["mods"], 60));
    fixture.write("mods/keep.txt", b"before");
    #[cfg(windows)]
    let script = "echo late> mods\\late.txt\nping -n 30 127.0.0.1 >nul";
    #[cfg(not(windows))]
    let script = "printf late > mods/late.txt\nsleep 30";
    fixture.install_tool(script);
    let mut store = fixture.store();
    let control = OperationControl::default();
    let token = control.token().clone();
    let cancel = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(250));
        token.cancel();
    });

    let error = run_deploy(
        &fixture.roots(),
        &mut store,
        GAME_ID,
        &fixture.game,
        None,
        &control,
    )
    .expect_err("cancelled");
    cancel.join().expect("cancel thread");

    assert_eq!(code(&error), ErrorCode::Cancelled);
    assert_eq!(
        fs::read_to_string(fixture.game.join("mods/keep.txt")).expect("keep"),
        "before"
    );
    assert!(!fixture.game.join("mods/late.txt").exists());
    assert_eq!(pending_count(&store), 0);
    assert!(snapshot_names(&store).is_empty());
}

#[test]
fn refuses_an_output_that_overlaps_a_managed_file() {
    let fixture = Fixture::new(deploy(&["mods"], 60));
    fixture.write("mods/managed.txt", b"mine");
    fixture.install_tool(SUCCESS_SCRIPT);
    let mut store = fixture.store();
    let installation = fixture.installation();
    store
        .connection
        .execute(
            "INSERT INTO managed_packages(id, game_path, archive_blake3)
             VALUES ('pkg', ?1, 'hash')",
            params![installation.to_string_lossy().as_ref()],
        )
        .expect("package");
    store
        .connection
        .execute(
            "INSERT INTO managed_files
                 (game_path, root, path_key, relative_path, package_id, blake3, bytes)
             VALUES (?1, 'game', ?2, 'mods/managed.txt', 'pkg', 'hash', 4)",
            params![
                installation.to_string_lossy().as_ref(),
                crate::transactions::ownership_key("mods/managed.txt")
            ],
        )
        .expect("managed file");

    let error = run(&fixture, &mut store).expect_err("managed overlap");

    assert_eq!(code(&error), ErrorCode::DeployOutputUnsafe);
    assert_eq!(
        fs::read_to_string(fixture.game.join("mods/managed.txt")).expect("managed"),
        "mine"
    );
    assert!(!fixture.game.join("mods/one.txt").exists());
    assert_eq!(pending_count(&store), 0);
    assert!(snapshot_names(&store).is_empty());
    assert!(store
        .generated_files(&installation)
        .expect("generated")
        .is_empty());
    assert!(store.history(Some(GAME_ID)).expect("history").is_empty());
}

#[test]
fn prunes_snapshots_beyond_the_newest_three() {
    let fixture = Fixture::new(deploy(&["mods", "r6/cache/modded"], 60));
    fixture.install_tool(SUCCESS_SCRIPT);
    let mut store = fixture.store();

    let mut operations = Vec::new();
    for _ in 0..4 {
        let result = run(&fixture, &mut store).expect("deploy");
        operations.push(result.operation_id);
    }

    let snapshots = snapshot_names(&store);
    assert_eq!(snapshots.len(), 3, "{snapshots:?}");
    assert!(!snapshots.contains(&operations[0]));
    assert!(snapshots.contains(&operations[1]));
    assert!(snapshots.contains(&operations[3]));
    assert_eq!(store.history(Some(GAME_ID)).expect("history").len(), 4);
}
