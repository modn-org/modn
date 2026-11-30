//! `modn scan --match-catalog` matches a manual install against a catalog
//! release without an archive from the user.

#[path = "support/main_bucket.rs"]
mod main_bucket;

use serde_json::{json, Value};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Output;
use zip::write::SimpleFileOptions;

const A: &str = "archive/pc/mod/a.archive";
const B: &str = "archive/pc/mod/b.archive";
const URL: &str = "https://127.0.0.1:9/releases/manual-1.0.zip";

struct Fixture {
    _temp: tempfile::TempDir,
    root: PathBuf,
    game: PathBuf,
    state: PathBuf,
    cache: PathBuf,
}

fn pin(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

fn fixture() -> Fixture {
    let temp = tempfile::tempdir().expect("temporary fixture");
    let root = temp.path().to_path_buf();
    let game = root.join("game");
    fs::create_dir_all(game.join("archive/pc/mod")).expect("mod directory");
    fs::create_dir_all(game.join("bin/x64")).expect("game directories");
    fs::write(game.join("bin/x64/Cyberpunk2077.exe"), b"game").expect("game marker");
    fs::write(game.join(A), b"alpha").expect("manual file");
    fs::write(game.join(B), b"bravo").expect("manual file");
    let state = root.join("state");
    main_bucket::seed_state(&state);
    Fixture {
        _temp: temp,
        cache: root.join("cache"),
        root,
        game,
        state,
    }
}

fn cli(fixture: &Fixture, args: &[&str]) -> Output {
    main_bucket::command(env!("CARGO_BIN_EXE_modn"))
        .args(["--game", "cyberpunk-2077", "--json", "--state-dir"])
        .arg(&fixture.state)
        .env("MODN_CACHE", &fixture.cache)
        .args(args)
        .output()
        .expect("real CLI process")
}

fn json(output: &Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("JSON")
}

fn release_archive(path: &Path) -> String {
    let mut zip = zip::ZipWriter::new(File::create(path).expect("archive"));
    for (name, bytes) in [(A, b"alpha"), (B, b"bravo")] {
        zip.start_file(name, SimpleFileOptions::default())
            .expect("member");
        zip.write_all(bytes).expect("member bytes");
    }
    zip.finish().expect("closed archive");
    pin(&fs::read(path).expect("archive bytes"))
}

fn add_bucket(fixture: &Fixture, hash: &str) {
    let bucket = fixture.root.join("local");
    fs::create_dir_all(bucket.join("mods/cyberpunk-2077")).expect("bucket");
    fs::write(
        bucket.join("bucket.json"),
        json!({"schema_version": 2, "name": "local", "title": "Local"}).to_string(),
    )
    .expect("bucket metadata");
    let manifest = json!({
        "schema_version": 2, "id": "manual-pack", "game": "cyberpunk-2077",
        "name": "Manual pack", "version": "1.0", "archive_format": "zip",
        "blake3": hash, "sources": [{"kind": "https", "url": URL}]
    });
    fs::write(
        bucket.join("mods/cyberpunk-2077/manual-pack.json"),
        manifest.to_string(),
    )
    .expect("manifest");
    let added = cli(
        fixture,
        &["bucket", "add", "local", bucket.to_str().expect("path")],
    );
    json(&added);
}

#[test]
fn scan_match_catalog_finds_an_exact_candidate_from_the_catalog_release() {
    let fixture = fixture();
    let archive = fixture.root.join("release.zip");
    let hash = release_archive(&archive);
    add_bucket(&fixture, &hash);
    fs::create_dir_all(&fixture.cache).expect("cache");
    let entry = fixture.cache.join(format!(
        "cyberpunk-2077#manual-pack#1.0#{}.zip",
        &pin(URL.as_bytes())[..7]
    ));
    fs::copy(&archive, &entry).expect("seed cache");
    let path = fixture.game.to_str().expect("game");

    let before = json(&cli(&fixture, &["list", "--path", path]));
    let report = json(&cli(
        &fixture,
        &["scan", "--path", path, "--match-catalog", "manual-pack"],
    ));
    let candidates = report["adoption_candidates"]
        .as_array()
        .expect("candidates");
    assert_eq!(candidates.len(), 1, "{report}");
    assert_eq!(candidates[0]["confidence"], "exact", "{report}");
    assert_eq!(candidates[0]["mod_id"], "manual-pack", "{report}");
    assert_eq!(candidates[0]["version"], "1.0", "{report}");
    assert_eq!(
        json(&cli(&fixture, &["list", "--path", path])),
        before,
        "matching records no ownership"
    );

    let missing = cli(
        &fixture,
        &["scan", "--path", path, "--match-catalog", "absent-pack"],
    );
    assert!(!missing.status.success());
    assert!(
        String::from_utf8_lossy(&missing.stderr).contains("MOD_NOT_FOUND")
            || String::from_utf8_lossy(&missing.stdout).contains("MOD_NOT_FOUND"),
        "{}",
        String::from_utf8_lossy(&missing.stderr)
    );
}

#[test]
fn adopt_catalog_records_ownership_from_the_catalog_release() {
    let fixture = fixture();
    let archive = fixture.root.join("release.zip");
    let hash = release_archive(&archive);
    add_bucket(&fixture, &hash);
    fs::create_dir_all(&fixture.cache).expect("cache");
    let entry = fixture.cache.join(format!(
        "cyberpunk-2077#manual-pack#1.0#{}.zip",
        &pin(URL.as_bytes())[..7]
    ));
    fs::copy(&archive, &entry).expect("seed cache");
    let path = fixture.game.to_str().expect("game");

    let neither = cli(&fixture, &["adopt", "--path", path, "--dry-run"]);
    assert!(
        !neither.status.success(),
        "an archive or --catalog is required"
    );

    let preview = json(&cli(
        &fixture,
        &[
            "adopt",
            "--catalog",
            "manual-pack",
            "--path",
            path,
            "--dry-run",
        ],
    ));
    assert_eq!(preview["plan"]["archive_blake3"], hash, "{preview}");

    let adopted = json(&cli(
        &fixture,
        &[
            "adopt",
            "--catalog",
            "manual-pack",
            "--path",
            path,
            "--acknowledge",
            "--yes",
        ],
    ));
    assert_eq!(
        adopted["files"].as_array().map(Vec::len),
        Some(2),
        "{adopted}"
    );
    let listed = json(&cli(&fixture, &["list", "--path", path])).to_string();
    assert!(
        listed.contains(adopted["id"].as_str().expect("id")),
        "{listed}"
    );
    assert_eq!(fs::read(fixture.game.join(A)).expect("file"), b"alpha");
}
