#[path = "support/catalog.rs"]
mod support;

#[path = "support/git_fixture.rs"]
mod git_fixture;

#[path = "support/main_bucket.rs"]
mod main_bucket;
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use support::{error, Fixture};
use zip::write::SimpleFileOptions;

fn plugin_archive(fixture: &Fixture, name: &str) -> (PathBuf, String) {
    let path = fixture.temp.path().join(format!("{name}.zip"));
    let mut zip = zip::ZipWriter::new(fs::File::create(&path).expect("archive"));
    zip.start_file(
        format!("Demo/package/plugins/{name}.plugin"),
        SimpleFileOptions::default(),
    )
    .expect("entry");
    zip.write_all(name.as_bytes()).expect("payload");
    zip.finish().expect("finish");
    let digest = blake3::hash(&fs::read(&path).expect("bytes"))
        .to_hex()
        .to_string();
    (path, digest)
}

fn manifest(fixture: &Fixture, id: &str, hash: &str, dependencies: &[&str], extra: Value) {
    let mut manifest = json!({
        "schema_version":2, "id":id, "game":"test-game", "name":id,
        "version":"1.0", "archive_format":"zip", "blake3":hash,
        "sources":[{"kind":"manual","filename":format!("{id}.zip")}],
        "dependencies":dependencies
    });
    if let (Some(manifest), Value::Object(extra)) = (manifest.as_object_mut(), extra) {
        manifest.extend(extra);
    }
    fs::write(
        fixture
            .temp
            .path()
            .join(format!("deps/mods/test-game/{id}.json")),
        serde_json::to_vec(&manifest).expect("JSON"),
    )
    .expect("manifest");
}

struct Stack {
    fixture: Fixture,
    base: PathBuf,
    middle: PathBuf,
    top: PathBuf,
}

fn stack(middle_extra: Value) -> Stack {
    let fixture = Fixture::new();
    let (base, base_hash) = plugin_archive(&fixture, "base");
    let (middle, middle_hash) = plugin_archive(&fixture, "middle");
    let (top, top_hash) = plugin_archive(&fixture, "top");
    fixture.bucket("deps", "test-game", "base", &base_hash, &[]);
    manifest(&fixture, "middle", &middle_hash, &["base"], middle_extra);
    manifest(&fixture, "top", &top_hash, &["middle"], json!({}));
    fixture.register();
    Stack {
        fixture,
        base,
        middle,
        top,
    }
}

fn run(fixture: &Fixture, args: &[&str], files: &[&Path]) -> std::process::Output {
    let mut all: Vec<std::ffi::OsString> = args.iter().map(Into::into).collect();
    for file in files {
        all.push("--file".into());
        all.push(file.as_os_str().to_owned());
    }
    main_bucket::command(env!("CARGO_BIN_EXE_modn"))
        .arg("--state-dir")
        .arg(&fixture.state)
        .env("MODN_GAME_MODULES_DIR", &fixture.modules)
        .args(all)
        .output()
        .expect("run CLI")
}

fn managed(fixture: &Fixture) -> usize {
    let output = fixture.run(&["--json", "list"]);
    assert!(output.status.success(), "{}", error(&output));
    let list: Value = serde_json::from_slice(&output.stdout).expect("JSON");
    list.as_array().expect("array").len()
}

fn git_fallback_bucket(fixture: &Fixture, root: &Path, commit: &str, base_hash: &str) {
    let bucket = root.join("git-fallback");
    let game = bucket.join("mods/test-game");
    fs::create_dir_all(&game).expect("bucket directory");
    fs::write(
        bucket.join("bucket.json"),
        br#"{"schema_version":2,"name":"git-fallback","title":"Git fallback"}"#,
    )
    .expect("bucket metadata");
    let base = json!({
        "schema_version": 2,
        "id": "base",
        "game": "test-game",
        "name": "Base",
        "version": "1.0",
        "archive_format": "zip",
        "blake3": base_hash,
        "sources": [{"kind": "manual", "filename": "base.zip"}],
    });
    fs::write(
        game.join("base.json"),
        serde_json::to_vec(&base).expect("JSON"),
    )
    .expect("base manifest");
    let top = json!({
        "schema_version": 2,
        "id": "top",
        "game": "test-game",
        "name": "Top",
        "version": "1.0",
        "dependencies": ["base"],
        "sources": [
            {"kind": "git", "repository": "fixture/missing", "commit": commit},
            {"kind": "git", "repository": "fixture/project", "commit": commit},
        ],
    });
    fs::write(
        game.join("top.json"),
        serde_json::to_vec(&top).expect("JSON"),
    )
    .expect("top manifest");
    let result = fixture.run_paths(&["bucket", "add", "git-fallback"], &[&bucket]);
    assert!(result.status.success(), "{}", error(&result));
}

fn run_git(fixture: &Fixture, base: &Path, args: &[&str]) -> std::process::Output {
    main_bucket::command(env!("CARGO_BIN_EXE_modn"))
        .arg("--state-dir")
        .arg(&fixture.state)
        .env("MODN_GAME_MODULES_DIR", &fixture.modules)
        .env("MODN_TEST_GIT_REMOTE_BASE", git_fixture::file_url(base))
        .args(args)
        .output()
        .expect("run CLI")
}

#[test]
fn a_stack_install_records_the_source_that_served_the_archive() {
    let fixture = Fixture::new();
    let repository = git_fixture::repository(fixture.temp.path());
    let (base, base_hash) = plugin_archive(&fixture, "base");
    git_fallback_bucket(&fixture, fixture.temp.path(), &repository.later, &base_hash);
    fixture.register();

    let installed = run_git(
        &fixture,
        &repository.base,
        &[
            "--json",
            "install",
            "top",
            "--yes",
            "--file",
            base.to_str().expect("base path"),
        ],
    );
    assert!(installed.status.success(), "{}", error(&installed));

    let output = fixture.run(&["--json", "history"]);
    assert!(output.status.success(), "{}", error(&output));
    let operations: Value = serde_json::from_slice(&output.stdout).expect("history JSON");
    let packages = operations[0]["packages"].as_array().expect("packages");
    let top = packages
        .iter()
        .find(|package| package["mod_id"] == "top")
        .expect("top package record");
    assert_eq!(top["release_after"]["source"]["kind"], "git", "{top}");
    assert_eq!(
        top["release_after"]["source"]["repository"], "fixture/project",
        "the record must name the Git source that served the archive: {top}"
    );
    assert!(fixture.game.join("addons/git-source.plugin").is_file());
}

#[test]
fn missing_dependencies_install_with_the_mod_in_order_after_one_approval() {
    let Stack {
        fixture,
        base,
        middle,
        top,
    } = stack(json!({}));
    let files = [top.as_path(), base.as_path(), middle.as_path()];
    let preview = run(&fixture, &["--json", "install", "top", "--dry-run"], &files);
    assert!(preview.status.success(), "{}", error(&preview));
    let plan: Value = serde_json::from_slice(&preview.stdout).expect("JSON");
    assert_eq!(plan["dependencies"][0]["archive"], json!(base));
    assert_eq!(plan["dependencies"][1]["archive"], json!(middle));
    assert!(!fixture.game.join("addons").exists());

    let installed = run(&fixture, &["--json", "install", "top", "--yes"], &files);
    assert!(installed.status.success(), "{}", error(&installed));
    let report: Value = serde_json::from_slice(&installed.stdout).expect("JSON");
    let order: Vec<&str> = report["stack"]
        .as_array()
        .expect("stack")
        .iter()
        .map(|member| member["package"].as_str().expect("reference"))
        .collect();
    assert_eq!(
        order,
        [
            "deps/test-game/base",
            "deps/test-game/middle",
            "deps/test-game/top"
        ]
    );
    for name in ["base", "middle", "top"] {
        let file = fixture.game.join(format!("addons/{name}.plugin"));
        assert_eq!(fs::read(file).expect("installed"), name.as_bytes());
    }
    assert_eq!(managed(&fixture), 3);

    let base_id = report["stack"][0]["installed"]["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let blocked = fixture.run_paths(
        &["uninstall", &base_id, "--yes", "--path"],
        &[&fixture.game],
    );
    assert!(!blocked.status.success());
    assert!(
        error(&blocked).contains("required by"),
        "{}",
        error(&blocked)
    );
}

#[test]
fn a_failed_member_rolls_back_the_whole_stack() {
    let Stack {
        fixture,
        base,
        middle,
        top,
    } = stack(json!({}));
    fs::create_dir_all(fixture.game.join("addons")).expect("addons");
    let occupied = fixture.game.join("addons/top.plugin");
    fs::write(&occupied, b"user file").expect("unmanaged file");

    let files = [base.as_path(), middle.as_path(), top.as_path()];
    let failed = run(&fixture, &["install", "top", "--yes"], &files);
    assert!(!failed.status.success());
    let message = error(&failed);
    assert!(message.contains("rolled back 2 package(s)"), "{message}");
    assert!(message.contains("deps/test-game/top"), "{message}");
    assert!(!fixture.game.join("addons/base.plugin").exists());
    assert!(!fixture.game.join("addons/middle.plugin").exists());
    assert_eq!(fs::read(&occupied).expect("unmanaged"), b"user file");
    assert_eq!(managed(&fixture), 0);

    let base_only = run(&fixture, &["install", "base", "--yes"], &[&base]);
    assert!(base_only.status.success(), "{}", error(&base_only));
    assert_eq!(managed(&fixture), 1);
}

#[test]
fn a_missing_dependency_archive_blocks_before_any_write() {
    let Stack {
        fixture,
        middle,
        top,
        ..
    } = stack(json!({}));
    let state = fixture.state.join("state.sqlite");
    let before = fs::read(&state).expect("registered state");
    let blocked = run(&fixture, &["install", "top", "--yes"], &[&top, &middle]);
    assert!(!blocked.status.success());
    let message = error(&blocked);
    assert!(
        message.contains(
            "dependency not installed: deps/test-game/base 1.0; download \"fixture.zip\" manually"
        ),
        "{message}"
    );
    assert!(!message.contains("deps/test-game/middle 1.0"), "{message}");
    assert!(!fixture.game.join("addons").exists());
    assert_eq!(fs::read(&state).expect("state"), before);

    let (other, _) = plugin_archive(&fixture, "other");
    let unknown = run(&fixture, &["install", "top", "--yes"], &[&top, &other]);
    assert!(!unknown.status.success());
    assert!(
        error(&unknown)
            .contains("does not match catalog manifest of deps/test-game/top or its dependencies"),
        "{}",
        error(&unknown)
    );
}

#[test]
fn declared_executables_need_explicit_approval_before_the_stack_starts() {
    let Stack {
        fixture,
        base,
        middle,
        top,
    } = stack(json!({"executables": ["engine/tools/fixture.exe"]}));
    let files = [base.as_path(), middle.as_path(), top.as_path()];
    let blocked = run(&fixture, &["install", "top", "--yes"], &files);
    assert!(!blocked.status.success());
    let message = error(&blocked);
    assert!(message.contains("engine/tools/fixture.exe"), "{message}");
    assert!(message.contains("--allow-executable"), "{message}");
    assert!(!fixture.game.join("addons").exists());
    assert_eq!(managed(&fixture), 0);

    let approved = run(
        &fixture,
        &[
            "install",
            "top",
            "--yes",
            "--allow-executable",
            "engine/tools/fixture.exe",
        ],
        &files,
    );
    assert!(approved.status.success(), "{}", error(&approved));
    assert_eq!(managed(&fixture), 3);
}

#[test]
fn dependencies_sharing_one_archive_install_it_once() {
    let fixture = Fixture::new();
    let (shared, shared_hash) = plugin_archive(&fixture, "shared");
    let (top, top_hash) = plugin_archive(&fixture, "top");
    fixture.bucket("deps", "test-game", "a", &shared_hash, &[]);
    manifest(&fixture, "b", &shared_hash, &[], json!({}));
    manifest(&fixture, "top", &top_hash, &["a", "b"], json!({}));
    fixture.register();

    let installed = run(
        &fixture,
        &["--json", "install", "top", "--yes"],
        &[&shared, &top],
    );
    assert!(installed.status.success(), "{}", error(&installed));
    let report: Value = serde_json::from_slice(&installed.stdout).expect("JSON");
    let order: Vec<&str> = report["stack"]
        .as_array()
        .expect("stack")
        .iter()
        .map(|member| member["package"].as_str().expect("reference"))
        .collect();
    assert_eq!(order, ["deps/test-game/a", "deps/test-game/top"]);
    assert_eq!(managed(&fixture), 2);

    let fixture = Fixture::new();
    let (archive, hash) = plugin_archive(&fixture, "same");
    fixture.bucket("deps", "test-game", "base", &hash, &[]);
    manifest(&fixture, "top", &hash, &["base"], json!({}));
    fixture.register();
    let refused = run(&fixture, &["install", "top", "--yes"], &[&archive]);
    assert!(!refused.status.success());
    assert!(
        error(&refused).contains("also the archive of a missing dependency"),
        "{}",
        error(&refused)
    );
    assert!(!fixture.game.join("addons").exists());

    let fixture = Fixture::new();
    let (shared, shared_hash) = plugin_archive(&fixture, "shared");
    let (x, x_hash) = plugin_archive(&fixture, "x");
    let (top, top_hash) = plugin_archive(&fixture, "top");
    fixture.bucket("deps", "test-game", "a", &shared_hash, &[]);
    manifest(&fixture, "b", &shared_hash, &["x"], json!({}));
    manifest(&fixture, "x", &x_hash, &[], json!({}));
    manifest(&fixture, "top", &top_hash, &["a", "b"], json!({}));
    fixture.register();
    let refused = run(&fixture, &["install", "top", "--yes"], &[&shared, &x, &top]);
    assert!(!refused.status.success());
    assert!(
        error(&refused).contains(
            "deps/test-game/a and deps/test-game/b share one archive but declare different dependencies or conflicts"
        ),
        "{}",
        error(&refused)
    );
    assert!(!fixture.game.join("addons").exists());
    assert_eq!(managed(&fixture), 0);
}

#[test]
fn uninstall_takes_catalog_names_and_removes_related_packages_on_request() {
    let Stack {
        fixture,
        base,
        middle,
        top,
    } = stack(json!({}));
    let files = [base.as_path(), middle.as_path(), top.as_path()];
    let installed = run(&fixture, &["install", "top", "--yes"], &files);
    assert!(installed.status.success(), "{}", error(&installed));
    let listed = fixture.run(&["list"]);
    let listing = String::from_utf8_lossy(&listed.stdout);
    assert!(
        listing.contains("deps/test-game/middle, 1 owned files"),
        "{listing}"
    );

    let preview = fixture.run(&["--json", "uninstall", "top", "--dry-run", "--include-deps"]);
    assert!(preview.status.success(), "{}", error(&preview));
    let report: Value = serde_json::from_slice(&preview.stdout).expect("JSON");
    assert_eq!(report["dry_run"], json!(true));
    let order: Vec<&str> = report["packages"]
        .as_array()
        .expect("packages")
        .iter()
        .map(|package| package["catalog"]["mod_id"].as_str().expect("mod"))
        .collect();
    assert_eq!(order, ["top", "middle", "base"]);
    assert_eq!(managed(&fixture), 3);

    let both = fixture.run(&["uninstall", "top", "--dry-run", "--yes"]);
    assert!(!both.status.success());
    let bare = fixture.run(&["uninstall", "top"]);
    assert!(!bare.status.success());
    assert!(error(&bare).contains("--dry-run"), "{}", error(&bare));

    let refused = fixture.run(&["uninstall", "middle", "--yes"]);
    assert!(!refused.status.success());
    assert!(
        error(&refused).contains("is required by"),
        "{}",
        error(&refused)
    );
    assert_eq!(managed(&fixture), 3);

    let cascade = fixture.run(&["--json", "uninstall", "middle", "--cascade", "--yes"]);
    assert!(cascade.status.success(), "{}", error(&cascade));
    let report: Value = serde_json::from_slice(&cascade.stdout).expect("JSON");
    assert_eq!(report["uninstalled"], json!("middle"));
    let removed: Vec<&str> = report["packages"]
        .as_array()
        .expect("packages")
        .iter()
        .map(|package| package.as_str().expect("package ID"))
        .collect();
    assert_eq!(removed.len(), 2);
    let operation_id = report["operation_id"]
        .as_str()
        .expect("a multi-package uninstall names the newest record it committed");
    let operations: Value =
        serde_json::from_slice(&fixture.run(&["--json", "history"]).stdout).expect("history JSON");
    let operations = operations.as_array().expect("history array");
    assert_eq!(operations[0]["id"], operation_id);
    assert_eq!(operations[0]["kind"], "uninstall");
    assert_eq!(
        operations[0]["packages"][0]["package_id_before"],
        removed[1]
    );
    assert!(!fixture.game.join("addons/top.plugin").exists());
    assert!(!fixture.game.join("addons/middle.plugin").exists());
    assert!(fixture.game.join("addons/base.plugin").is_file());

    let last = fixture.run(&["uninstall", "deps/test-game/base", "--yes"]);
    assert!(last.status.success(), "{}", error(&last));
    assert_eq!(managed(&fixture), 0);
    assert!(!fixture.game.join("addons").exists());
    let unknown = fixture.run(&["uninstall", "base", "--yes"]);
    assert!(error(&unknown).contains("no managed package matches base"));
}

#[test]
fn stack_install_progress_json_emits_commit_once_after_member_extract_and_stage() {
    let Stack {
        fixture,
        base,
        middle,
        top,
    } = stack(json!({}));
    let files = [top.as_path(), base.as_path(), middle.as_path()];
    let output = run(
        &fixture,
        &["--json", "--progress", "json", "install", "top", "--yes"],
        &files,
    );
    assert!(output.status.success(), "{}", error(&output));
    let phases: Vec<String> = String::from_utf8_lossy(&output.stderr)
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter_map(|value| value["phase"].as_str().map(str::to_owned))
        .collect();
    let commits: Vec<usize> = phases
        .iter()
        .enumerate()
        .filter_map(|(idx, phase)| (phase == "commit").then_some(idx))
        .collect();
    assert_eq!(commits.len(), 1, "{phases:?}");
    let commit_index = commits[0];
    assert!(
        phases[commit_index + 1..]
            .iter()
            .all(|phase| phase != "extract" && phase != "stage"),
        "extract/stage emitted after commit: {phases:?}"
    );
    assert_eq!(phases.last().map(String::as_str), Some("result"));
}
