//! `modn pack export` writes a pack lockfile of exact releases, and
//! `modn pack import` installs it as one stack or changes nothing.

#[path = "support/catalog.rs"]
mod catalog;
#[path = "support/main_bucket.rs"]
mod main_bucket;

use catalog::{error, Fixture};
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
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

fn manifest(fixture: &Fixture, file: &str, id: &str, version: &str, hash: &str, deps: &[&str]) {
    let manifest = json!({
        "schema_version":2, "id":id, "game":"test-game", "name":id,
        "version":version, "archive_format":"zip", "blake3":hash,
        "sources":[{"kind":"manual","filename":format!("{id}.zip")}],
        "dependencies":deps
    });
    fs::write(
        fixture
            .temp
            .path()
            .join(format!("kit/mods/test-game/{file}.json")),
        serde_json::to_vec(&manifest).expect("JSON"),
    )
    .expect("manifest");
}

struct Kit {
    fixture: Fixture,
    files: Vec<PathBuf>,
    old_extra: String,
}

/// `base`, `loader` (needs `base`) and `extra` at 1.0, and `extra` 0.9.
fn kit() -> Kit {
    let fixture = Fixture::new();
    let (base, base_hash) = plugin_archive(&fixture, "base");
    let (loader, loader_hash) = plugin_archive(&fixture, "loader");
    let (extra, extra_hash) = plugin_archive(&fixture, "extra");
    let (old, old_hash) = plugin_archive(&fixture, "extra-old");
    fixture.bucket("kit", "test-game", "base", &base_hash, &[]);
    manifest(&fixture, "loader", "loader", "1.0", &loader_hash, &["base"]);
    manifest(&fixture, "extra", "extra", "1.0", &extra_hash, &[]);
    manifest(&fixture, "extra@0.9", "extra", "0.9", &old_hash, &[]);
    fixture.register();
    Kit {
        fixture,
        files: vec![base, loader, extra, old],
        old_extra: old_hash,
    }
}

/// Run `args` with the archives at `files`, as indexes into `kit.files`.
fn with_files(kit: &Kit, mut args: Vec<String>, files: &[usize]) -> Output {
    for file in files.iter().map(|index| &kit.files[*index]) {
        args.push("--file".into());
        args.push(file.to_string_lossy().into_owned());
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    kit.fixture.run(&args)
}

fn import(kit: &Kit, pack: &Path, files: &[usize]) -> Output {
    let args = ["--json", "pack", "import", &pack.to_string_lossy(), "--yes"]
        .iter()
        .map(|arg| (*arg).to_owned())
        .collect();
    with_files(kit, args, files)
}

/// The managed packages as `mod version`, sorted.
fn managed(fixture: &Fixture) -> Vec<String> {
    let output = fixture.run(&["--json", "list"]);
    assert!(output.status.success(), "{}", error(&output));
    let list: Value = serde_json::from_slice(&output.stdout).expect("JSON");
    let mut ids: Vec<String> = list
        .as_array()
        .expect("array")
        .iter()
        .map(|package| {
            format!(
                "{} {}",
                package["catalog"]["mod_id"].as_str().expect("mod"),
                package["version"].as_str().expect("version")
            )
        })
        .collect();
    ids.sort();
    ids
}

fn write_pack(kit: &Kit, packages: &Value) -> PathBuf {
    let path = kit.fixture.temp.path().join("pack.json");
    let pack = json!({"schema_version": 1, "game": "test-game", "packages": packages});
    fs::write(&path, serde_json::to_vec(&pack).expect("JSON")).expect("pack");
    path
}

#[test]
fn an_exported_pack_imports_the_same_releases_in_one_transaction() {
    let kit = kit();
    let steps: [(&[&str], &[usize]); 3] = [
        (&["install", "loader"], &[0, 1]),
        (&["install", "extra"], &[2]),
        (&["update", "kit/test-game/extra", "--version", "0.9"], &[3]),
    ];
    for (step, files) in steps {
        let mut args: Vec<String> = vec!["--json".into()];
        args.extend(step.iter().map(|arg| (*arg).to_owned()));
        args.push("--yes".into());
        let output = with_files(&kit, args, files);
        assert!(output.status.success(), "{}", error(&output));
    }
    let expected = ["base 1.0", "extra 0.9", "loader 1.0"];
    assert_eq!(managed(&kit.fixture), expected);

    let pack = kit.fixture.temp.path().join("setup.pack.json");
    let output = kit.fixture.run(&[
        "--json",
        "pack",
        "export",
        "--output",
        &pack.to_string_lossy(),
    ]);
    assert!(output.status.success(), "{}", error(&output));
    let exported: Value = serde_json::from_slice(&fs::read(&pack).expect("pack")).expect("JSON");
    assert_eq!(exported["game"], "test-game");
    let entries = exported["packages"].as_array().expect("packages");
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[1]["mod"], "extra");
    assert_eq!(entries[1]["version"], "0.9");
    assert_eq!(entries[1]["blake3"], kit.old_extra.as_str());

    for id in ["loader", "base", "extra"] {
        let removed = kit.fixture.run(&["--json", "uninstall", id, "--yes"]);
        assert!(removed.status.success(), "{}", error(&removed));
    }
    assert!(managed(&kit.fixture).is_empty());

    let output = import(&kit, &pack, &[0, 1, 3]);
    assert!(output.status.success(), "{}", error(&output));
    assert_eq!(managed(&kit.fixture), expected);
    let history = kit.fixture.run(&["--json", "history"]);
    let operations: Value = serde_json::from_slice(&history.stdout).expect("history");
    assert_eq!(
        operations[0]["packages"]
            .as_array()
            .expect("packages")
            .len(),
        3,
        "the import is one transaction"
    );

    let again = import(&kit, &pack, &[]);
    assert!(
        error(&again).contains("ALREADY_INSTALLED"),
        "{}",
        error(&again)
    );
}

#[test]
fn a_pin_that_differs_from_the_bucket_is_refused_without_changes() {
    let kit = kit();
    let pack = write_pack(
        &kit,
        &json!([
            {"bucket": "kit", "mod": "extra", "version": "1.0", "blake3": kit.old_extra},
        ]),
    );
    let output = import(&kit, &pack, &[3]);
    assert!(!output.status.success());
    assert!(
        error(&output).contains("DIGEST_MISMATCH"),
        "{}",
        error(&output)
    );
    assert!(managed(&kit.fixture).is_empty());
}

#[test]
fn a_failed_import_leaves_the_previous_state() {
    let kit = kit();
    let output = kit.fixture.run(&[
        "--json",
        "install",
        "extra",
        "--yes",
        "--file",
        &kit.files[2].to_string_lossy(),
    ]);
    assert!(output.status.success(), "{}", error(&output));
    let base = blake3::hash(&fs::read(&kit.files[0]).expect("base"))
        .to_hex()
        .to_string();
    let loader = blake3::hash(&fs::read(&kit.files[1]).expect("loader"))
        .to_hex()
        .to_string();
    let pack = write_pack(
        &kit,
        &json!([
            {"bucket": "kit", "mod": "base", "version": "1.0", "blake3": base},
            {"bucket": "kit", "mod": "loader", "version": "1.0", "blake3": loader},
        ]),
    );
    let output = kit.fixture.run(&[
        "--json",
        "pack",
        "import",
        &pack.to_string_lossy(),
        "--yes",
        "--file",
        &kit.files[0].to_string_lossy(),
    ]);
    assert!(!output.status.success(), "the loader archive is missing");
    assert_eq!(managed(&kit.fixture), ["extra 1.0"]);
}

#[test]
fn a_malformed_or_unpublished_pack_is_refused() {
    let kit = kit();
    let pack = write_pack(
        &kit,
        &json!([
            {"bucket": "kit", "mod": "extra", "version": "2.0", "blake3": kit.old_extra},
        ]),
    );
    let output = import(&kit, &pack, &[3]);
    assert!(
        error(&output).contains("MOD_NOT_FOUND"),
        "{}",
        error(&output)
    );
    fs::write(&pack, b"{\"schema_version\": 1, \"game\": \"test-game\"}").expect("pack");
    let output = import(&kit, &pack, &[3]);
    assert!(!output.status.success());
    assert!(
        error(&output).contains("malformed pack"),
        "{}",
        error(&output)
    );
    assert!(managed(&kit.fixture).is_empty());
}
