//! `modn scan --match` reports adoption candidates without writing (#250).

#[path = "support/main_bucket.rs"]
mod main_bucket;

use serde_json::Value;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Output;
use tempfile::{tempdir, TempDir};
use zip::write::SimpleFileOptions;

const A: &str = "archive/pc/mod/a.archive";
const B: &str = "archive/pc/mod/b.archive";

fn fixture() -> (TempDir, PathBuf, PathBuf) {
    let temp = tempdir().expect("temporary fixture");
    let game = temp.path().join("game");
    fs::create_dir_all(game.join("archive/pc/mod")).expect("mod directory");
    fs::create_dir_all(game.join("bin/x64")).expect("game directories");
    fs::write(game.join("bin/x64/Cyberpunk2077.exe"), b"game").expect("game marker");
    fs::write(game.join(A), b"alpha").expect("manual file");
    fs::write(game.join(B), b"bravo").expect("manual file");
    let state = temp.path().join("state");
    main_bucket::seed_state(&state);
    (temp, game, state)
}

fn archive(path: &Path, entries: &[(&str, &[u8])]) {
    let mut zip = zip::ZipWriter::new(File::create(path).expect("archive"));
    for (name, bytes) in entries {
        zip.start_file(*name, SimpleFileOptions::default())
            .expect("member");
        zip.write_all(bytes).expect("member bytes");
    }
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

fn json(output: &Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("JSON")
}

#[test]
fn scan_match_ranks_candidates_and_the_exact_one_adopts_with_approval() {
    let (temp, game, state) = fixture();
    let exact = temp.path().join("exact.zip");
    archive(&exact, &[(A, b"alpha"), (B, b"bravo")]);
    let partial = temp.path().join("partial.zip");
    archive(&partial, &[(A, b"alpha"), (B, b"BRAVO")]);
    let exact_path = exact.to_str().expect("UTF-8 path");
    let partial_path = partial.to_str().expect("UTF-8 path");

    let before = json(&cli(&state, &game, &["list"]));
    let plain = json(&cli(&state, &game, &["scan"]));
    assert!(
        plain.get("adoption_candidates").is_none(),
        "plain scan is unchanged"
    );

    let report = json(&cli(
        &state,
        &game,
        &["scan", "--match", partial_path, "--match", exact_path],
    ));
    let candidates = report["adoption_candidates"]
        .as_array()
        .expect("candidates");
    assert_eq!(candidates.len(), 2);
    assert_eq!(candidates[0]["confidence"], "exact");
    assert_eq!(candidates[0]["archive"], exact_path);
    assert_eq!(candidates[1]["confidence"], "partial");
    assert_eq!(candidates[1]["files"][1]["evidence"], "crc32_mismatch");
    assert_eq!(
        json(&cli(&state, &game, &["list"])),
        before,
        "matching records no ownership"
    );

    let unapproved = cli(&state, &game, &["adopt", exact_path, "--yes"]);
    assert!(!unapproved.status.success(), "adoption needs --acknowledge");
    json(&cli(
        &state,
        &game,
        &["adopt", exact_path, "--acknowledge", "--yes"],
    ));
    let report = json(&cli(&state, &game, &["scan", "--match", exact_path]));
    let files = report["adoption_candidates"][0]["files"]
        .as_array()
        .expect("files");
    assert!(
        files.iter().all(|file| file["evidence"] == "managed"),
        "{files:?}"
    );
    assert_eq!(fs::read(game.join(A)).expect("kept"), b"alpha");
}

#[test]
fn scan_cluster_groups_unmanaged_files_by_folder_and_time() {
    let (_temp, game, state) = fixture();
    let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
    File::options()
        .write(true)
        .open(game.join(B))
        .expect("open")
        .set_modified(old)
        .expect("mtime");
    let plain = json(&cli(&state, &game, &["scan"]));
    assert!(plain.get("clusters").is_none(), "plain scan is unchanged");
    let report = json(&cli(&state, &game, &["scan", "--cluster"]));
    let clusters = report["clusters"].as_array().expect("clusters");
    assert_eq!(clusters.len(), 2, "{report:#}");
    assert_eq!(clusters[0]["files"][0]["relative_path"], B);
    assert_eq!(clusters[0]["first_modified"], 1_600_000_000);
    assert_eq!(clusters[1]["files"][0]["relative_path"], A);
    assert_eq!(clusters[1]["folders"][0], "archive/pc/mod");
    assert_eq!(clusters[1]["bytes"], 5);
    let text = main_bucket::command(env!("CARGO_BIN_EXE_modn"))
        .args(["--game", "cyberpunk-2077", "--state-dir"])
        .arg(&state)
        .args(["scan", "--cluster", "--path"])
        .arg(&game)
        .output()
        .expect("real CLI process");
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(
        text.contains("CLUSTER 1: 1 files, 5 bytes in archive/pc/mod"),
        "{text}"
    );
}
