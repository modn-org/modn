//! `modn collection suggest` offers a `main` collection once on a game's
//! first install, and `decline`, `install` and `--skip` answer it.

#[path = "support/catalog.rs"]
mod catalog;
#[path = "support/main_bucket.rs"]
mod main_bucket;

use catalog::{error, Fixture};
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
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

fn manifest(bucket: &Path, id: &str, hash: &str) {
    let folder = bucket.join("mods/test-game");
    fs::create_dir_all(&folder).expect("mods folder");
    let manifest = json!({
        "schema_version":2, "id":id, "game":"test-game", "name":id,
        "version":"1.0", "archive_format":"zip", "blake3":hash,
        "sources":[{"kind":"manual","filename":format!("{id}.zip")}],
    });
    fs::write(
        folder.join(format!("{id}.json")),
        serde_json::to_vec(&manifest).expect("JSON"),
    )
    .expect("manifest");
}

fn collection(bucket: &Path, id: &str, mods: &[&str], suggest: bool) {
    let folder = bucket.join("collections/test-game");
    fs::create_dir_all(&folder).expect("collection folder");
    let value = json!({
        "schema_version": 1, "id": id, "game": "test-game", "name": "Essentials",
        "summary": "Frameworks first.", "mods": mods,
        "suggest_on_first_install": suggest,
    });
    fs::write(
        folder.join(format!("{id}.json")),
        serde_json::to_vec(&value).expect("JSON"),
    )
    .expect("collection");
}

struct Setup {
    fixture: Fixture,
    frame: PathBuf,
    tools: PathBuf,
}

/// A `main` collection `essentials` of `frame` and `tools` for test-game.
fn setup() -> Setup {
    let fixture = Fixture::new();
    let main = fixture.state.join("buckets/main");
    let (frame, frame_hash) = plugin_archive(&fixture, "frame");
    let (tools, tools_hash) = plugin_archive(&fixture, "tools");
    manifest(&main, "frame", &frame_hash);
    manifest(&main, "tools", &tools_hash);
    collection(&main, "essentials", &["frame", "tools"], true);
    fixture.register();
    Setup {
        fixture,
        frame,
        tools,
    }
}

fn suggestion(fixture: &Fixture) -> Value {
    let output = fixture.run(&["--json", "--game", "test-game", "collection", "suggest"]);
    assert!(output.status.success(), "{}", error(&output));
    let value: Value = serde_json::from_slice(&output.stdout).expect("JSON");
    value["suggestion"].clone()
}

fn managed(fixture: &Fixture) -> Vec<String> {
    let output = fixture.run(&["--json", "list"]);
    assert!(output.status.success(), "{}", error(&output));
    let list: Value = serde_json::from_slice(&output.stdout).expect("JSON");
    let mut ids: Vec<String> = list
        .as_array()
        .expect("array")
        .iter()
        .map(|package| {
            package["catalog"]["mod_id"]
                .as_str()
                .expect("mod")
                .to_owned()
        })
        .collect();
    ids.sort();
    ids
}

fn path(file: &Path) -> String {
    file.to_string_lossy().into_owned()
}

#[test]
fn a_declined_suggestion_is_not_offered_again() {
    let setup = setup();
    let offered = suggestion(&setup.fixture);
    assert_eq!(offered["bucket"], "main");
    assert_eq!(offered["id"], "essentials");
    assert_eq!(offered["mods"][0]["id"], "frame");
    assert_eq!(offered["mods"][0]["installed"], false);

    let output = setup.fixture.run(&[
        "--json",
        "collection",
        "decline",
        "main/test-game/essentials",
    ]);
    assert!(output.status.success(), "{}", error(&output));
    assert!(
        suggestion(&setup.fixture).is_null(),
        "the answer is remembered"
    );
}

#[test]
fn an_installed_suggestion_with_a_skipped_mod_is_not_offered_again() {
    let setup = setup();
    let frame = path(&setup.frame);
    let output = setup.fixture.run(&[
        "--json",
        "collection",
        "install",
        "essentials",
        "--skip",
        "tools",
        "--yes",
        "--file",
        &frame,
    ]);
    assert!(output.status.success(), "{}", error(&output));
    assert_eq!(
        managed(&setup.fixture),
        ["frame"],
        "--skip leaves tools out"
    );
    assert!(suggestion(&setup.fixture).is_null());

    let output = setup.fixture.run(&[
        "--json",
        "collection",
        "install",
        "essentials",
        "--skip",
        "absent",
        "--yes",
    ]);
    assert!(!output.status.success());
    assert!(
        error(&output).contains("MOD_NOT_FOUND"),
        "{}",
        error(&output)
    );
}

#[test]
fn an_installation_with_managed_packages_gets_no_suggestion() {
    let setup = setup();
    let tools = path(&setup.tools);
    let output = setup
        .fixture
        .run(&["--json", "install", "tools", "--yes", "--file", &tools]);
    assert!(output.status.success(), "{}", error(&output));
    assert!(suggestion(&setup.fixture).is_null());
}

#[test]
fn other_buckets_never_suggest() {
    let fixture = Fixture::new();
    fixture.bucket_with(
        "community",
        "test-game",
        "helper",
        &"1".repeat(64),
        &[],
        json!({}),
    );
    collection(
        &fixture.temp.path().join("community"),
        "starter",
        &["helper"],
        true,
    );
    fixture.register();
    assert!(suggestion(&fixture).is_null());
    let output = fixture.run(&["--json", "collection", "decline", "starter"]);
    assert!(!output.status.success());
    assert!(
        error(&output).contains("COLLECTION_NOT_FOUND"),
        "{}",
        error(&output)
    );
}
