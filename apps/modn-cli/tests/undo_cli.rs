#[path = "support/main_bucket.rs"]
mod main_bucket;

#[path = "support/catalog.rs"]
mod support;

#[path = "support/undo.rs"]
mod undo;

use serde_json::json;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::Stdio;
use support::{error, Fixture};
use undo::{
    archive, cache, error_code, history, https, id_of, install, json_of, manifest, manifest_extra,
    nexus, nexus_url,
};

#[test]
fn undo_install_removes_the_package_and_records_the_target() {
    let fixture = Fixture::new();
    let (archive, digest) = fixture.archive();
    fixture.bucket("deps", "test-game", "example", &digest, &[]);
    fixture.register();
    assert!(install(&fixture, "example", &[&archive]).status.success());
    let installed = fixture.game.join("addons/example.plugin");
    assert!(installed.is_file());

    let operations = history(&fixture);
    let target = id_of(&operations[0]);
    let undone = fixture.run(&["--json", "undo", &target, "--yes"]);
    assert!(undone.status.success(), "{}", error(&undone));
    assert!(!installed.exists());
    assert!(json_of(&fixture.run(&["--json", "list"]))
        .as_array()
        .expect("list")
        .is_empty());

    let operations = history(&fixture);
    assert_eq!(operations.len(), 2);
    let record = &operations[0];
    assert_eq!(record["kind"], "uninstall");
    assert_eq!(record["undoes"], target);
    assert_eq!(record["packages"][0]["mod_id"], "example");
    assert!(record["packages"][0]["files"][0]["digest_before"].is_string());
    assert!(record["packages"][0]["files"][0]["digest_after"].is_null());
}

#[test]
fn undo_by_id_selects_the_game_of_the_operation() {
    let fixture = Fixture::new();
    let (archive, digest) = fixture.archive();
    fixture.bucket("deps", "test-game", "example", &digest, &[]);
    fixture.register();
    fixture.register_native();
    let addon = fixture.game.join("addons/example.plugin");
    let installed = fixture.run_paths(
        &[
            "--json",
            "--game",
            "test-game",
            "install",
            "example",
            "--yes",
            "--file",
        ],
        &[&archive],
    );
    assert!(installed.status.success(), "{}", error(&installed));
    let target = id_of(&history(&fixture)[0]);

    let plain = fixture.run(&["--json", "undo", "--yes"]);
    assert_eq!(error_code(&plain), "GAME_NOT_SELECTED");
    let other = fixture.run(&[
        "--json",
        "--game",
        "native-injector-game",
        "undo",
        &target,
        "--yes",
    ]);
    assert_eq!(error_code(&other), "UNDO_NOT_FOUND");
    assert!(addon.is_file());

    let undone = fixture.run(&["--json", "undo", &target, "--yes"]);
    assert!(undone.status.success(), "{}", error(&undone));
    assert!(!addon.exists());
}

#[test]
fn undo_by_id_changes_only_the_installation_of_the_operation() {
    let mut fixture = Fixture::new();
    let (archive, digest) = fixture.archive();
    fixture.bucket("deps", "test-game", "example", &digest, &[]);
    let first = fixture.game.clone();
    let second = first.with_file_name("second-game");
    fs::create_dir_all(second.join("bin")).expect("second game");
    fs::write(second.join("bin/TestGame.exe"), b"game-exe").expect("marker");
    let mut targets = Vec::new();
    for game in [&first, &second] {
        fixture.game.clone_from(game);
        fixture.register();
        let installed = fixture.run_paths(
            &["install", "example", "--yes", "--file"],
            &[&archive, Path::new("--path"), game],
        );
        assert!(installed.status.success(), "{}", error(&installed));
        targets.push(id_of(&history(&fixture)[0]));
    }

    let undone = fixture.run(&["--json", "undo", &targets[0], "--yes"]);

    assert!(undone.status.success(), "{}", error(&undone));
    assert!(!first.join("addons/example.plugin").exists());
    assert!(second.join("addons/example.plugin").is_file());
}

#[test]
fn undo_update_restores_the_previous_release_from_the_cache() {
    let fixture = Fixture::new();
    let (v1, v1_hash) = archive(&fixture, "v1", &[("example.plugin", "one")]);
    let (v2, v2_hash) = archive(&fixture, "v2", &[("example.plugin", "two")]);
    let v1_url = "https://example.invalid/example-1.0.zip";
    let v2_url = "https://example.invalid/example-2.0.zip";
    fixture.bucket("deps", "test-game", "example", &v1_hash, &[]);
    manifest(&fixture, "example", "1.0", &v1_hash, https(v1_url));
    fixture.register();
    cache(&fixture, "example", "1.0", v1_url, &v1);
    assert!(install(&fixture, "example", &[]).status.success());

    manifest(&fixture, "example", "2.0", &v2_hash, https(v2_url));
    let updated = fixture.run_paths(
        &["--json", "update", "example", "--yes", "--file"],
        &[v2.as_path()],
    );
    assert!(updated.status.success(), "{}", error(&updated));
    let addon = fixture.game.join("addons/example.plugin");
    assert_eq!(fs::read_to_string(&addon).expect("v2"), "two");

    let operations = history(&fixture);
    let target = id_of(&operations[0]);
    assert_eq!(operations[0]["kind"], "update");
    let undone = fixture.run(&["--json", "undo", &target, "--yes"]);
    assert!(undone.status.success(), "{}", error(&undone));
    assert_eq!(fs::read_to_string(&addon).expect("v1"), "one");

    let operations = history(&fixture);
    assert_eq!(operations[0]["undoes"], target);
    assert_eq!(
        operations[0]["packages"][0]["release_after"]["version"],
        "1.0"
    );
    assert_eq!(
        operations[0]["packages"][0]["release_before"]["version"],
        "2.0"
    );
}

#[test]
fn undo_uninstall_restores_the_recorded_release() {
    let fixture = Fixture::new();
    let (v1, v1_hash) = archive(&fixture, "v1", &[("example.plugin", "one")]);
    let url = "https://example.invalid/example-1.0.zip";
    fixture.bucket("deps", "test-game", "example", &v1_hash, &[]);
    manifest(&fixture, "example", "1.0", &v1_hash, https(url));
    fixture.register();
    cache(&fixture, "example", "1.0", url, &v1);
    assert!(install(&fixture, "example", &[]).status.success());
    let addon = fixture.game.join("addons/example.plugin");
    assert!(fixture
        .run(&["uninstall", "example", "--yes"])
        .status
        .success());
    assert!(!addon.exists());

    let operations = history(&fixture);
    let target = id_of(&operations[0]);
    let undone = fixture.run(&["--json", "undo", &target, "--yes"]);
    assert!(undone.status.success(), "{}", error(&undone));
    assert_eq!(fs::read_to_string(&addon).expect("restored"), "one");

    let operations = history(&fixture);
    assert_eq!(operations[0]["kind"], "install");
    assert_eq!(operations[0]["undoes"], target);
    assert_eq!(
        operations[0]["packages"][0]["release_after"]["version"],
        "1.0"
    );
}

#[test]
fn undo_uninstall_restores_a_nexus_release_from_the_cache() {
    let fixture = Fixture::new();
    let (archive, digest) = archive(&fixture, "nexus", &[("example.plugin", "one")]);
    fixture.bucket("deps", "test-game", "example", &digest, &[]);
    manifest(&fixture, "example", "1.0", &digest, nexus());
    cache(&fixture, "example", "1.0", nexus_url(), &archive);
    fixture.register();
    let installed = install(&fixture, "example", &[]);
    assert!(installed.status.success(), "{}", error(&installed));
    let addon = fixture.game.join("addons/example.plugin");
    assert!(fixture
        .run(&["uninstall", "example", "--yes"])
        .status
        .success());
    assert!(!addon.exists());

    let uninstall = history(&fixture)[0].clone();
    assert_eq!(
        uninstall["packages"][0]["release_before"]["archive_blake3"],
        digest
    );
    let target = id_of(&uninstall);
    let undone = fixture.run(&["--json", "undo", &target, "--yes"]);
    assert!(undone.status.success(), "{}", error(&undone));
    assert_eq!(fs::read_to_string(&addon).expect("restored"), "one");

    let operations = history(&fixture);
    assert_eq!(operations[0]["kind"], "install");
    assert_eq!(operations[0]["undoes"], target);
    assert_eq!(
        operations[0]["packages"][0]["files"][0]["digest_after"],
        uninstall["packages"][0]["files"][0]["digest_before"]
    );
}

#[test]
fn undo_uninstall_refuses_a_nexus_release_when_the_archive_is_not_cached() {
    let fixture = Fixture::new();
    let (archive, digest) = archive(&fixture, "nexus", &[("example.plugin", "one")]);
    fixture.bucket("deps", "test-game", "example", &digest, &[]);
    manifest(&fixture, "example", "1.0", &digest, nexus());
    cache(&fixture, "example", "1.0", nexus_url(), &archive);
    fixture.register();
    let installed = install(&fixture, "example", &[]);
    assert!(installed.status.success(), "{}", error(&installed));
    assert!(fixture
        .run(&["uninstall", "example", "--yes"])
        .status
        .success());
    let target = id_of(&history(&fixture)[0]);
    fs::remove_dir_all(fixture.state.join("cache")).expect("clear cache");

    let before_history = history(&fixture);
    let before_packages = json_of(&fixture.run(&["--json", "list"]));
    let marker = fs::read(fixture.game.join("bin/TestGame.exe")).expect("game marker");
    let refused = fixture.run(&["--json", "undo", &target, "--yes"]);
    assert!(!refused.status.success());
    assert_eq!(error_code(&refused), "UNDO_FAILED");
    let message = error(&refused);
    assert!(message.contains("no longer cached"), "{message}");
    assert!(message.contains("nxm"), "{message}");
    assert_eq!(history(&fixture), before_history);
    assert_eq!(json_of(&fixture.run(&["--json", "list"])), before_packages);
    assert_eq!(
        fs::read(fixture.game.join("bin/TestGame.exe")).expect("marker"),
        marker
    );
    assert!(!fixture.game.join("addons/example.plugin").exists());
}

#[test]
fn undo_install_removes_a_file_install_recorded_with_the_pinned_catalog_source() {
    let fixture = Fixture::new();
    let (archive, digest) = fixture.archive();
    let url = "https://example.invalid/example-1.0.zip";
    fixture.bucket("deps", "test-game", "example", &digest, &[]);
    manifest(&fixture, "example", "1.0", &digest, https(url));
    fixture.register();
    cache(&fixture, "example", "1.0", url, &archive);

    let installed = install(&fixture, "example", &[&archive]);
    assert!(installed.status.success(), "{}", error(&installed));
    let operations = history(&fixture);
    let record = &operations[0];
    assert_eq!(
        record["packages"][0]["release_after"]["source"]["kind"], "https",
        "{record}"
    );
    assert_eq!(record["packages"][0]["release_after"]["source"]["url"], url);

    let target = id_of(record);
    let undone = fixture.run(&["--json", "undo", &target, "--yes"]);
    assert!(undone.status.success(), "{}", error(&undone));
    assert!(!fixture.game.join("addons/example.plugin").exists());
}

#[test]
fn undo_restores_a_manual_source_from_the_kept_archive() {
    let fixture = Fixture::new();
    let (archive, digest) = fixture.archive();
    fixture.bucket("deps", "test-game", "example", &digest, &[]);
    fixture.register();

    let installed = install(&fixture, "example", &[&archive]);
    assert!(installed.status.success(), "{}", error(&installed));
    let operations = history(&fixture);
    assert_eq!(
        operations[0]["packages"][0]["release_after"]["source"]["kind"], "manual",
        "{}",
        operations[0]
    );

    assert!(fixture
        .run(&["uninstall", "example", "--yes"])
        .status
        .success());
    let target = id_of(&history(&fixture)[0]);
    fs::remove_file(&archive).expect("the user deletes the download");
    let undone = fixture.run(&["--json", "undo", &target, "--yes"]);
    assert!(undone.status.success(), "{}", error(&undone));
    assert!(fixture.game.join("addons/example.plugin").exists());
}

#[test]
fn undo_uninstall_refuses_a_manual_source_before_changes() {
    let fixture = Fixture::new();
    let (archive, digest) = fixture.archive();
    fixture.bucket("deps", "test-game", "example", &digest, &[]);
    fixture.register();
    assert!(install(&fixture, "example", &[&archive]).status.success());
    assert!(fixture
        .run(&["uninstall", "example", "--yes"])
        .status
        .success());
    let target = id_of(&history(&fixture)[0]);
    fs::remove_dir_all(fixture.state.join("cache")).expect("empty cache");

    let refused = fixture.run(&["--json", "undo", &target, "--yes"]);
    assert!(!refused.status.success());
    assert_eq!(error_code(&refused), "UNDO_SOURCE_MANUAL");
    let message = error(&refused);
    assert!(message.contains("manual source"), "{message}");
    assert!(message.contains("install --file"), "{message}");
    assert!(!fixture.game.join("addons/example.plugin").exists());
    assert_eq!(history(&fixture).len(), 2);
}

#[test]
fn undo_refuses_conflicts_unknown_ids_pins_and_missing_yes() {
    let fixture = Fixture::new();
    let (v1, v1_hash) = archive(&fixture, "v1", &[("example.plugin", "one")]);
    let (v2, v2_hash) = archive(&fixture, "v2", &[("example.plugin", "two")]);
    fixture.bucket("deps", "test-game", "example", &v1_hash, &[]);
    fixture.register();
    assert!(install(&fixture, "example", &[&v1]).status.success());
    let install_id = id_of(&history(&fixture)[0]);

    let unknown = fixture.run(&["--json", "undo", "txn-nope", "--yes"]);
    assert!(!unknown.status.success());
    assert_eq!(error_code(&unknown), "UNDO_NOT_FOUND");

    let no_yes = fixture.run(&["--json", "undo", &install_id]);
    assert!(!no_yes.status.success());
    assert_eq!(error_code(&no_yes), "INVALID_ARGUMENTS");
    assert!(String::from_utf8_lossy(&no_yes.stdout).contains(&install_id));

    let dry_run = fixture.run(&["--json", "undo", &install_id, "--dry-run"]);
    assert!(dry_run.status.success(), "{}", error(&dry_run));
    assert!(fixture.game.join("addons/example.plugin").exists());
    assert_eq!(history(&fixture).len(), 1);

    let packages = json_of(&fixture.run(&["--json", "list"]));
    let package_id = packages[0]["id"].as_str().expect("package ID");
    assert!(fixture.run(&["pin", package_id]).status.success());
    let pinned = fixture.run(&["--json", "undo", &install_id, "--yes"]);
    assert!(!pinned.status.success());
    assert_eq!(error_code(&pinned), "PACKAGE_PINNED");
    assert!(fixture.run(&["unpin", package_id]).status.success());

    manifest(
        &fixture,
        "example",
        "2.0",
        &v2_hash,
        json!({"kind": "manual", "filename": "v2.zip"}),
    );
    let updated = fixture.run_paths(
        &["--json", "update", "example", "--yes", "--file"],
        &[v2.as_path()],
    );
    assert!(updated.status.success(), "{}", error(&updated));
    let update_id = id_of(&history(&fixture)[0]);
    let conflict = fixture.run(&["--json", "undo", &install_id, "--yes"]);
    assert!(!conflict.status.success());
    assert_eq!(error_code(&conflict), "UNDO_CONFLICT");
    assert!(
        error(&conflict).contains(&update_id),
        "{}",
        error(&conflict)
    );
}

#[test]
fn undo_a_stack_install_removes_and_restores_every_member_atomically() {
    let fixture = Fixture::new();
    let (base, base_hash) = archive(&fixture, "base", &[("base.plugin", "base")]);
    let (middle, middle_hash) = archive(&fixture, "middle", &[("middle.plugin", "middle")]);
    let (top, top_hash) = archive(&fixture, "top", &[("top.plugin", "top")]);
    let base_url = "https://example.invalid/base-1.0.zip";
    let middle_url = "https://example.invalid/middle-1.0.zip";
    let top_url = "https://example.invalid/top-1.0.zip";
    fixture.bucket("deps", "test-game", "base", &base_hash, &[]);
    manifest(&fixture, "base", "1.0", &base_hash, https(base_url));
    manifest_extra(
        &fixture,
        "middle",
        "1.0",
        &middle_hash,
        https(middle_url),
        json!({"dependencies": ["base"]}),
    );
    manifest_extra(
        &fixture,
        "top",
        "1.0",
        &top_hash,
        https(top_url),
        json!({"dependencies": ["middle"]}),
    );
    cache(&fixture, "base", "1.0", base_url, &base);
    cache(&fixture, "middle", "1.0", middle_url, &middle);
    cache(&fixture, "top", "1.0", top_url, &top);
    fixture.register();
    let installed = install(&fixture, "top", &[]);
    assert!(installed.status.success(), "{}", error(&installed));
    for file in ["base.plugin", "middle.plugin", "top.plugin"] {
        assert!(fixture.game.join("addons").join(file).is_file());
    }
    let operations = history(&fixture);
    assert_eq!(operations.len(), 1);
    assert_eq!(
        operations[0]["packages"]
            .as_array()
            .expect("packages")
            .len(),
        3
    );
    let target = id_of(&operations[0]);

    let undone = fixture.run(&["--json", "undo", &target, "--yes"]);
    assert!(undone.status.success(), "{}", error(&undone));
    for file in ["base.plugin", "middle.plugin", "top.plugin"] {
        assert!(!fixture.game.join("addons").join(file).exists());
    }
    let operations = history(&fixture);
    assert_eq!(operations[0]["undoes"], target);
    assert_eq!(
        operations[0]["packages"]
            .as_array()
            .expect("packages")
            .len(),
        3
    );
    assert_eq!(operations[0]["kind"], "uninstall");

    let uninstall_id = id_of(&operations[0]);
    let restored = fixture.run(&["--json", "undo", &uninstall_id, "--yes"]);
    assert!(restored.status.success(), "{}", error(&restored));
    for file in ["base.plugin", "middle.plugin", "top.plugin"] {
        assert!(fixture.game.join("addons").join(file).is_file());
    }
    let operations = history(&fixture);
    assert_eq!(operations[0]["undoes"], uninstall_id);
    assert_eq!(
        operations[0]["packages"]
            .as_array()
            .expect("packages")
            .len(),
        3
    );
    assert_eq!(operations[0]["kind"], "install");
}

#[test]
fn a_cancel_line_stops_undo_before_the_commit_point() {
    let fixture = Fixture::new();
    let (archive, digest) = fixture.archive();
    fixture.bucket("deps", "test-game", "example", &digest, &[]);
    fixture.register();
    assert!(install(&fixture, "example", &[&archive]).status.success());
    let target = id_of(&history(&fixture)[0]);

    let mut command = main_bucket::command(env!("CARGO_BIN_EXE_modn"));
    command
        .arg("--state-dir")
        .arg(&fixture.state)
        .env("MODN_GAME_MODULES_DIR", &fixture.modules)
        .args(["--json", "--progress", "json", "undo", &target, "--yes"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().expect("spawn modn");
    child
        .stdin
        .as_mut()
        .expect("stdin")
        .write_all(b"cancel\n")
        .expect("cancel line");
    drop(child.stdin.take());
    let output = child.wait_with_output().expect("modn output");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(r#""error":"CANCELLED""#), "{stderr}");
    assert!(fixture.game.join("addons/example.plugin").exists());
    assert_eq!(history(&fixture).len(), 1);
}

#[test]
fn undo_update_restores_a_release_that_another_package_shadows() {
    let fixture = Fixture::new();
    let shared = "example.plugin";
    let (v1, v1_hash) = archive(
        &fixture,
        "v1",
        &[(shared, "one"), ("dropped.plugin", "one")],
    );
    let (v2, v2_hash) = archive(&fixture, "v2", &[(shared, "two")]);
    let (top, top_hash) = archive(&fixture, "top", &[(shared, "top")]);
    let url = "https://example.invalid/example-1.0.zip";
    fixture.bucket("deps", "test-game", "example", &v1_hash, &[]);
    manifest(&fixture, "example", "1.0", &v1_hash, https(url));
    manifest(
        &fixture,
        "top",
        "1.0",
        &top_hash,
        https("https://example.invalid/top-1.0.zip"),
    );
    fixture.register();
    cache(&fixture, "example", "1.0", url, &v1);
    assert!(install(&fixture, "example", &[]).status.success());
    let installed = install(&fixture, "top", &[&top]);
    assert!(installed.status.success(), "{}", error(&installed));

    manifest(
        &fixture,
        "example",
        "2.0",
        &v2_hash,
        https("https://example.invalid/example-2.0.zip"),
    );
    let updated = fixture.run_paths(
        &["--json", "update", "example", "--yes", "--file"],
        &[v2.as_path()],
    );
    assert!(updated.status.success(), "{}", error(&updated));
    let shared = fixture.game.join("addons").join(shared);
    let dropped = fixture.game.join("addons/dropped.plugin");
    assert_eq!(fs::read_to_string(&shared).expect("winner"), "top");
    assert!(!dropped.exists());

    let target = id_of(&history(&fixture)[0]);
    let preview = fixture.run(&["--json", "undo", &target, "--dry-run"]);
    assert!(preview.status.success(), "{}", error(&preview));
    let undone = fixture.run(&["--json", "undo", &target, "--yes"]);
    assert!(undone.status.success(), "{}", error(&undone));
    assert_eq!(fs::read_to_string(&shared).expect("winner"), "top");
    assert_eq!(fs::read_to_string(&dropped).expect("restored"), "one");
    assert!(fixture.run(&["uninstall", "top", "--yes"]).status.success());
    assert_eq!(fs::read_to_string(&shared).expect("claimant"), "one");
}
