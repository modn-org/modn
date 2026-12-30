#[path = "support/catalog.rs"]
mod support;

#[path = "support/main_bucket.rs"]
mod main_bucket;

use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, SystemTime};
use support::{error, Fixture};

fn base_command(data: &Path, state: &Path) -> Command {
    let mut command = Command::new(main_bucket::modn_binary());
    command
        .env("LOCALAPPDATA", data)
        .env("APPDATA", data)
        .env("MODN_APPDATA", data)
        .env_remove("MODN_CACHE")
        .env_remove("MODN_MAIN_BUCKET_SOURCE")
        .env_remove("MODN_GAME_MODULES_DIR")
        .env_remove("MODN_NEXUS_API_KEY")
        .env_remove("MODN_TEST_MAIN_BUCKET_PUBLIC_KEY")
        .arg("--state-dir")
        .arg(state);
    command
}

fn fixture_command(fixture: &Fixture, args: &[&str]) -> Output {
    base_command(fixture.temp.path(), &fixture.state)
        .env("MODN_GAME_MODULES_DIR", &fixture.modules)
        .args(args)
        .output()
        .expect("run modn fixture command")
}

fn success(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("UTF-8 output")
}

fn seed_local_bucket(root: &Path) {
    let directory = root.join("mods/test-game");
    fs::create_dir_all(&directory).expect("local bucket folder");
    fs::write(
        root.join("bucket.json"),
        r#"{"schema_version":2,"name":"community","title":"Community"}"#,
    )
    .expect("local bucket metadata");
    let manifest = json!({
        "schema_version": 2,
        "id": "example",
        "game": "test-game",
        "name": "Example",
        "version": "1.0",
        "archive_format": "zip",
        "blake3": "a".repeat(64),
        "sources": [{"kind": "manual", "filename": "example.zip"}],
        "dependencies": []
    });
    fs::write(
        directory.join("example.json"),
        serde_json::to_vec(&manifest).expect("manifest JSON"),
    )
    .expect("local bucket manifest");
}

fn pack_tree(source: &Path, current: &Path, entries: &mut Vec<(String, Vec<u8>)>) {
    for entry in fs::read_dir(current).expect("fixture directory") {
        let path = entry.expect("fixture entry").path();
        if path.is_dir() {
            pack_tree(source, &path, entries);
        } else {
            entries.push((
                path.strip_prefix(source)
                    .expect("fixture relative path")
                    .to_str()
                    .expect("fixture UTF-8 path")
                    .replace('\\', "/"),
                fs::read(path).expect("fixture file"),
            ));
        }
    }
}

fn pack(source: &Path, zip: &Path) {
    let mut entries = Vec::new();
    pack_tree(source, source, &mut entries);
    entries.sort();
    let mut writer = zip::ZipWriter::new(fs::File::create(zip).expect("fixture ZIP"));
    for (name, bytes) in entries {
        writer
            .start_file(name, zip::write::SimpleFileOptions::default())
            .expect("fixture ZIP entry");
        writer.write_all(&bytes).expect("fixture ZIP bytes");
    }
    writer.finish().expect("fixture ZIP complete");
}

fn packed_main(data: &Path) -> PathBuf {
    let tree = tempfile::tempdir().expect("fixture tree directory");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../buckets/main");
    copy_tree(&source, tree.path());
    let zip = data.join("main.zip");
    pack(tree.path(), &zip);
    main_bucket::write_signature(tree.path(), &zip);
    zip
}

fn copy_tree(source: &Path, target: &Path) {
    fs::create_dir_all(target).expect("fixture tree");
    for entry in fs::read_dir(source).expect("fixture entries") {
        let entry = entry.expect("fixture entry");
        if entry.file_name() == ".git" {
            continue;
        }
        let target = target.join(entry.file_name());
        if entry.file_type().expect("fixture entry type").is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).expect("fixture tree file");
        }
    }
}

#[test]
fn bucket_status_reports_missing_and_updated_main_with_registered_buckets() {
    let data = tempfile::tempdir().expect("data directory");
    let state = data.path().join("state");
    let local = data.path().join("community");
    seed_local_bucket(&local);
    main_bucket::seed_state(&state);

    let add = base_command(data.path(), &state)
        .args(["bucket", "add", "community"])
        .arg(&local)
        .output()
        .expect("add local bucket");
    success(add);
    fs::remove_dir_all(state.join("buckets/main")).expect("remove seeded main");

    let before = base_command(data.path(), &state)
        .args(["--json", "bucket", "status"])
        .output()
        .expect("bucket status before update");
    let before: Value = serde_json::from_str(&success(before)).expect("status JSON");
    assert_eq!(before["present"], false);
    assert_eq!(before["name"], "main");
    assert!(before["title"].is_null());
    assert!(before["release"].is_null());
    assert!(before["digest"].is_null());
    assert!(before["sequence"].is_null());
    assert!(before["updated_at"].is_null());
    let registered = before["buckets"].as_array().expect("registered buckets");
    assert_eq!(registered.len(), 1);
    assert_eq!(registered[0]["name"], "community");
    assert_eq!(registered[0]["title"], "Community");
    let canonical_local = local.canonicalize().expect("local bucket canonical path");
    assert_eq!(
        registered[0]["path"].as_str().map(Path::new),
        Some(canonical_local.as_path())
    );

    let zip = packed_main(data.path());
    let source = zip.to_str().expect("zip path");
    let update = base_command(data.path(), &state)
        .env("MODN_MAIN_BUCKET_SOURCE", source)
        .env(
            "MODN_TEST_MAIN_BUCKET_PUBLIC_KEY",
            main_bucket::test_public_key(),
        )
        .args(["bucket", "update"])
        .output()
        .expect("signed main update");
    success(update);

    let after = base_command(data.path(), &state)
        .args(["--json", "bucket", "status"])
        .output()
        .expect("bucket status after update");
    let after: Value = serde_json::from_str(&success(after)).expect("status JSON");
    assert_eq!(after["present"], true);
    assert_eq!(after["name"], "main");
    assert_eq!(after["title"], "Modn Official Bucket");
    assert!(after["release"].is_null());
    assert!(after["digest"]
        .as_str()
        .is_some_and(|digest| digest.len() == 64));
    assert!(after["updated_at"]
        .as_str()
        .is_some_and(|updated| updated.ends_with('Z')));
    let registered = after["buckets"].as_array().expect("registered buckets");
    assert_eq!(registered.len(), 1);
    assert_eq!(registered[0]["name"], "community");
    assert!(
        state.join("buckets/registrations/community.json").is_file(),
        "registrations live under the selected state directory"
    );

    fs::remove_dir_all(&local).expect("remove the local bucket");
    let broken = base_command(data.path(), &state)
        .args(["--json", "bucket", "status"])
        .output()
        .expect("bucket status with a missing local bucket");
    let broken: Value = serde_json::from_str(&success(broken)).expect("status JSON");
    assert_eq!(broken["present"], true);
    assert_eq!(broken["buckets"][0]["name"], "community");
    assert!(broken["buckets"][0]["error"]
        .as_str()
        .is_some_and(|error| !error.is_empty()));
}

#[test]
fn bucket_update_progress_json_streams_events_and_keeps_json_result_on_stdout() {
    let data = tempfile::tempdir().expect("data directory");
    let state = data.path().join("state");
    let zip = packed_main(data.path());
    let output = base_command(data.path(), &state)
        .env("MODN_MAIN_BUCKET_SOURCE", zip.to_str().expect("zip path"))
        .env(
            "MODN_TEST_MAIN_BUCKET_PUBLIC_KEY",
            main_bucket::test_public_key(),
        )
        .args(["--json", "--progress", "json", "bucket", "update"])
        .output()
        .expect("bucket update with progress");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let report: Value = serde_json::from_slice(&output.stdout).expect("stdout JSON");
    assert_eq!(report["bucket"], "main");
    assert_eq!(report["changed"], true);
    assert!(report["digest"]
        .as_str()
        .is_some_and(|digest| digest.len() == 64));
    assert!(report["signed_by"]
        .as_str()
        .is_some_and(|key_id| !key_id.is_empty()));
    assert!(report["updated_at"].is_string());

    let stderr = String::from_utf8(output.stderr).expect("UTF-8 stderr");
    let events: Vec<Value> = stderr
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|_| panic!("progress line: {line}")))
        .collect();
    let phases: Vec<&str> = events
        .iter()
        .map(|event| event["phase"].as_str().expect("phase field"))
        .collect();
    assert_eq!(phases.first().copied(), Some("resolve"));
    assert!(phases.contains(&"download"), "{phases:?}");
    assert!(phases.contains(&"extract"), "{phases:?}");
    assert!(phases.contains(&"commit"), "{phases:?}");
    let last = events.last().expect("completion event");
    assert_eq!(last["phase"], "result");
    assert_eq!(last["outcome"], "succeeded");
}

fn cache_archive_path(fixture: &Fixture, id: &str) -> PathBuf {
    let url = format!("https://127.0.0.1:9/releases/{id}-1.0.zip");
    let hash = blake3::hash(url.as_bytes()).to_hex().to_string();
    fixture
        .state
        .join("cache")
        .join(format!("test-game#{id}#1.0#{}.zip", &hash[..7]))
}

fn rewrite_to_https(fixture: &Fixture, id: &str) {
    let manifest_path = fixture
        .temp
        .path()
        .join(format!("deps/mods/test-game/{id}.json"));
    let mut manifest: Value =
        serde_json::from_slice(&fs::read(&manifest_path).expect("manifest")).expect("JSON");
    manifest["sources"] = json!([{
        "kind": "https",
        "url": format!("https://127.0.0.1:9/releases/{id}-1.0.zip")
    }]);
    fs::write(
        &manifest_path,
        serde_json::to_vec(&manifest).expect("manifest JSON"),
    )
    .expect("write manifest");
}

#[test]
fn cache_show_and_rm_unused_keep_active_archive_and_remove_only_unused() {
    let fixture = Fixture::new();
    let (archive, pin) = fixture.archive();
    fixture.bucket("deps", "test-game", "active", &pin, &[]);
    rewrite_to_https(&fixture, "active");
    fixture.register();

    let active_path = cache_archive_path(&fixture, "active");
    fs::create_dir_all(active_path.parent().expect("cache folder")).expect("cache folder");
    fs::copy(&archive, &active_path).expect("seed active archive");
    let unused_path = fixture
        .state
        .join("cache")
        .join("test-game#unused#1.0#aaaaaaa.zip");
    let unused_bytes = b"unused archive bytes for cache pruning";
    fs::write(&unused_path, unused_bytes).expect("seed unused archive");
    fs::File::options()
        .write(true)
        .open(&unused_path)
        .and_then(|file| file.set_modified(SystemTime::now() - Duration::from_secs(7200)))
        .expect("age unused archive");
    let active_size = fs::metadata(&active_path).expect("active size").len();
    let unused_size = unused_bytes.len() as u64;

    let install = fixture_command(&fixture, &["install", "active", "--yes"]);
    assert!(install.status.success(), "{}", error(&install));

    let show = fixture_command(&fixture, &["--json", "cache", "show"]);
    assert!(show.status.success(), "{}", error(&show));
    let listed: Value = serde_json::from_slice(&show.stdout).expect("cache show JSON");
    let entries = listed["entries"].as_array().expect("entries");
    assert_eq!(entries.len(), 2);
    let active = entries
        .iter()
        .find(|entry| entry["mod_id"] == "active")
        .expect("active entry");
    assert_eq!(active["bytes"], active_size);
    assert_eq!(active["retired"], false);
    assert_eq!(listed["bytes"], active_size + unused_size);
    assert_eq!(listed["unused_count"], 1);
    assert_eq!(listed["unused_bytes"], unused_size);

    let removed = fixture_command(&fixture, &["--json", "cache", "rm", "--unused"]);
    assert!(removed.status.success(), "{}", error(&removed));
    let removed: Value = serde_json::from_slice(&removed.stdout).expect("cache rm JSON");
    assert_eq!(removed["removed"], true);
    let entries = removed["entries"].as_array().expect("removed entries");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["mod_id"], "unused");
    assert_eq!(removed["bytes"], unused_size);
    assert!(!unused_path.exists());
    assert!(active_path.is_file());

    let after = fixture_command(&fixture, &["--json", "cache", "show"]);
    assert!(after.status.success(), "{}", error(&after));
    let after: Value = serde_json::from_slice(&after.stdout).expect("cache show JSON");
    let entries = after["entries"].as_array().expect("entries");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["mod_id"], "active");
    assert_eq!(after["bytes"], active_size);
    assert_eq!(after["unused_count"], 0);
    assert_eq!(after["unused_bytes"], 0);
    assert!(active_path.is_file());
}

fn read_all_files(root: &Path, output: &mut Vec<(PathBuf, Vec<u8>)>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries {
        let path = entry.expect("state entry").path();
        if path.is_dir() {
            read_all_files(&path, output);
        } else {
            output.push((path.clone(), fs::read(&path).expect("state file contents")));
        }
    }
}

#[test]
fn auth_nexus_status_json_reports_key_source_without_leaking_secret() {
    const SECRET: &str = "test-secret-nexus-key-do-not-leak";
    let data = tempfile::tempdir().expect("data directory");
    let state = data.path().join("state");
    fs::create_dir_all(&state).expect("state directory");

    let output = base_command(data.path(), &state)
        .env("MODN_NEXUS_API_KEY", SECRET)
        .args(["--json", "auth", "nexus", "status"])
        .output()
        .expect("nexus status");
    assert!(output.status.success(), "{}", error(&output));
    let status: Value = serde_json::from_slice(&output.stdout).expect("auth status JSON");
    assert_eq!(status["nexus_api_key"], "set");
    assert_eq!(status["source"], "MODN_NEXUS_API_KEY");
    assert!(!String::from_utf8_lossy(&output.stdout).contains(SECRET));
    assert!(!String::from_utf8_lossy(&output.stderr).contains(SECRET));

    let failed = base_command(data.path(), &state)
        .env("MODN_NEXUS_API_KEY", SECRET)
        .args(["cache", "rm"])
        .output()
        .expect("failing command for diagnostics log");
    assert!(!failed.status.success());
    assert!(!String::from_utf8_lossy(&failed.stdout).contains(SECRET));
    assert!(!String::from_utf8_lossy(&failed.stderr).contains(SECRET));

    let mut files = Vec::new();
    read_all_files(&state, &mut files);
    assert!(
        files
            .iter()
            .any(|(path, _)| path.file_name().is_some_and(|name| name == "log.txt")),
        "the failed command writes the diagnostics log"
    );
    for (path, bytes) in files {
        let text = String::from_utf8_lossy(&bytes);
        assert!(
            !text.contains(SECRET),
            "secret leaked into {}",
            path.display()
        );
    }
}
