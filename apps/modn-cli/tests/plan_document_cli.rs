//! The archive dry run prints the plan document, and `--review` pins it (#241).

#[path = "support/main_bucket.rs"]
mod main_bucket;

use modn_core::plan_document::PlanDocument;
use serde_json::Value;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Output;
use tempfile::{tempdir, TempDir};
use zip::write::SimpleFileOptions;

fn fixture() -> (TempDir, PathBuf, PathBuf, PathBuf) {
    let temp = tempdir().expect("temporary fixture");
    let game = temp.path().join("game");
    fs::create_dir_all(game.join("bin/x64")).expect("game directories");
    fs::write(game.join("bin/x64/Cyberpunk2077.exe"), b"game").expect("game marker");
    let state = temp.path().join("state");
    main_bucket::seed_state(&state);
    let archive = temp.path().join("weather.zip");
    write_archive(&archive, b"first");
    (temp, game, state, archive)
}

fn write_archive(path: &Path, bytes: &[u8]) {
    let mut zip = zip::ZipWriter::new(File::create(path).expect("archive"));
    zip.start_file(
        "archive/pc/mod/weather.archive",
        SimpleFileOptions::default(),
    )
    .expect("archive member");
    zip.write_all(bytes).expect("member bytes");
    zip.finish().expect("closed archive");
}

fn cli(state: &Path, game: &Path, args: &[&str]) -> Output {
    main_bucket::command(env!("CARGO_BIN_EXE_modn"))
        .args(["--game", "cyberpunk-2077", "--json", "--state-dir"])
        .arg(state)
        .args(args)
        .arg("--path")
        .arg(game)
        .output()
        .expect("real CLI process")
}

fn dry_run(state: &Path, game: &Path, archive: &Path) -> String {
    let output = cli(
        state,
        game,
        &[
            "install",
            archive.to_str().expect("UTF-8 path"),
            "--dry-run",
        ],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("UTF-8 JSON")
}

fn error_code(output: &Output) -> String {
    assert!(!output.status.success(), "the command must fail");
    let value: Value = serde_json::from_slice(&output.stderr).expect("JSON error");
    value["error"].as_str().expect("error code").to_owned()
}

#[test]
fn the_dry_run_prints_a_plan_document_with_its_review_identity() {
    let (_temp, game, state, archive) = fixture();
    let json = dry_run(&state, &game, &archive);
    let document = PlanDocument::decode(&json).expect("a valid plan document");
    assert!(document.reviewable());
    let value: Value = serde_json::from_str(&json).expect("JSON");
    assert_eq!(
        value["review_identity"],
        document.review_identity().as_str()
    );
    assert_eq!(
        dry_run(&state, &game, &archive),
        json,
        "the identity is stable"
    );
}

#[test]
fn an_install_with_the_reviewed_identity_writes_the_plan() {
    let (_temp, game, state, archive) = fixture();
    let document = PlanDocument::decode(&dry_run(&state, &game, &archive)).expect("document");
    let path = archive.to_str().expect("UTF-8 path");
    let review = document.review_identity().as_str();

    let output = cli(
        &state,
        &game,
        &["install", path, "--yes", "--review", review],
    );

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        fs::read(game.join("archive/pc/mod/weather.archive")).expect("installed file"),
        b"first"
    );
}

#[test]
fn a_changed_plan_is_stale_and_writes_nothing() {
    let (_temp, game, state, archive) = fixture();
    let document = PlanDocument::decode(&dry_run(&state, &game, &archive)).expect("document");
    write_archive(&archive, b"second");
    let path = archive.to_str().expect("UTF-8 path");
    let review = document.review_identity().as_str();

    let stale = cli(
        &state,
        &game,
        &["install", path, "--yes", "--review", review],
    );
    let malformed = cli(
        &state,
        &game,
        &["install", path, "--yes", "--review", "nope"],
    );

    assert_eq!(error_code(&stale), "PLAN_STALE");
    assert_eq!(error_code(&malformed), "PLAN_STALE");
    assert!(!game.join("archive").exists());
}

#[test]
fn a_review_identity_does_not_apply_to_a_cataloged_mod() {
    let (_temp, game, state, _archive) = fixture();
    let output = cli(
        &state,
        &game,
        &["install", "weather", "--yes", "--review", &"a".repeat(64)],
    );
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("--review applies only"));
}
