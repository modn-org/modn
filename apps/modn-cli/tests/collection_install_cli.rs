//! `modn collection install` installs the missing mods of a collection as
//! one stack: one transaction and one undo.

#[path = "support/catalog.rs"]
mod catalog;
#[path = "support/main_bucket.rs"]
mod main_bucket;

use catalog::{error, Fixture};
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::Output;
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

fn manifest(fixture: &Fixture, id: &str, hash: &str, dependencies: &[&str]) {
    let manifest = json!({
        "schema_version":2, "id":id, "game":"test-game", "name":id,
        "version":"1.0", "archive_format":"zip", "blake3":hash,
        "sources":[{"kind":"manual","filename":format!("{id}.zip")}],
        "dependencies":dependencies
    });
    fs::write(
        fixture
            .temp
            .path()
            .join(format!("kit/mods/test-game/{id}.json")),
        serde_json::to_vec(&manifest).expect("JSON"),
    )
    .expect("manifest");
}

fn collection(fixture: &Fixture, id: &str, mods: &[&str]) {
    let folder = fixture.temp.path().join("kit/collections/test-game");
    fs::create_dir_all(&folder).expect("collection folder");
    let value = json!({
        "schema_version": 1, "id": id, "game": "test-game", "name": "Starter",
        "summary": "A starter set.", "mods": mods,
    });
    fs::write(
        folder.join(format!("{id}.json")),
        serde_json::to_vec(&value).expect("JSON"),
    )
    .expect("collection");
}

struct Kit {
    fixture: Fixture,
    files: Vec<PathBuf>,
}

fn kit() -> Kit {
    let fixture = Fixture::new();
    let (base, base_hash) = plugin_archive(&fixture, "base");
    let (loader, loader_hash) = plugin_archive(&fixture, "loader");
    let (extra, extra_hash) = plugin_archive(&fixture, "extra");
    fixture.bucket("kit", "test-game", "base", &base_hash, &[]);
    manifest(&fixture, "loader", &loader_hash, &["base"]);
    manifest(&fixture, "extra", &extra_hash, &[]);
    collection(&fixture, "starter", &["loader", "extra"]);
    collection(&fixture, "broken", &["extra", "absent"]);
    fixture.register();
    Kit {
        fixture,
        files: vec![base, loader, extra],
    }
}

fn install(kit: &Kit, target: &str) -> Output {
    install_with(kit, target, &kit.files)
}

fn install_with(kit: &Kit, target: &str, files: &[PathBuf]) -> Output {
    let mut args: Vec<String> = ["--json", "collection", "install", target, "--yes"]
        .iter()
        .map(|arg| (*arg).to_owned())
        .collect();
    for file in files {
        args.push("--file".into());
        args.push(file.to_string_lossy().into_owned());
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    kit.fixture.run(&args)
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

#[test]
fn a_collection_installs_in_one_transaction_and_one_undo() {
    let kit = kit();
    let output = install(&kit, "starter");
    assert!(output.status.success(), "{}", error(&output));
    assert_eq!(managed(&kit.fixture), ["base", "extra", "loader"]);

    let history = kit.fixture.run(&["--json", "history"]);
    assert!(history.status.success(), "{}", error(&history));
    let operations: Value = serde_json::from_slice(&history.stdout).expect("history");
    let operations = operations.as_array().expect("operations");
    assert_eq!(operations.len(), 1, "one transaction");
    assert_eq!(
        operations[0]["packages"]
            .as_array()
            .expect("packages")
            .len(),
        3
    );

    let again = install(&kit, "starter");
    assert!(!again.status.success());
    assert!(
        error(&again).contains("ALREADY_INSTALLED"),
        "{}",
        error(&again)
    );

    let undone = kit.fixture.run(&["--json", "undo", "--yes"]);
    assert!(undone.status.success(), "{}", error(&undone));
    assert!(
        managed(&kit.fixture).is_empty(),
        "one undo removes the stack"
    );
}

#[test]
fn a_collection_with_an_unpublished_mod_is_refused_without_changes() {
    let kit = kit();
    let output = install(&kit, "broken");
    assert!(!output.status.success());
    let message = error(&output);
    assert!(
        message.contains("MOD_NOT_FOUND") && message.contains("absent"),
        "{message}"
    );
    assert!(managed(&kit.fixture).is_empty());
}

#[test]
fn installed_members_are_skipped() {
    let kit = kit();
    let mut args = vec!["--json", "install", "extra", "--yes", "--file"];
    let extra = kit.files[2].to_string_lossy().into_owned();
    args.push(&extra);
    let output = kit.fixture.run(&args);
    assert!(output.status.success(), "{}", error(&output));

    let output = install_with(&kit, "starter", &kit.files[..2]);
    assert!(output.status.success(), "{}", error(&output));
    assert_eq!(managed(&kit.fixture), ["base", "extra", "loader"]);
}
