//! A failed command appends one redacted entry to log.txt (#189).

#[path = "support/main_bucket.rs"]
mod main_bucket;

use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::Output;

fn cli(state: &Path, args: &[&str]) -> Output {
    main_bucket::command(env!("CARGO_BIN_EXE_modn"))
        .args(["--game", "cyberpunk-2077", "--json", "--state-dir"])
        .arg(state)
        .args(args)
        .output()
        .expect("real CLI process")
}

fn entries(state: &Path) -> Vec<Value> {
    fs::read_to_string(state.join("log.txt"))
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).expect("JSON line"))
        .collect()
}

#[test]
fn a_failed_command_appends_one_entry_without_secrets() {
    let temp = tempfile::tempdir().expect("temporary state");
    let state = temp.path().join("state");
    main_bucket::seed_state(&state);
    let game = temp.path().join("game");
    fs::create_dir_all(&game).expect("game folder");

    let link = "nxm://cyberpunk2077/mods/1/files/2?key=SECRETKEY123&expires=1";
    let output = cli(
        &state,
        &["install", "example", "--nxm", link, "--dry-run", "--path"]
            .into_iter()
            .chain([game.to_str().expect("UTF-8 path")])
            .collect::<Vec<_>>(),
    );
    assert!(!output.status.success());
    let reported: Value = serde_json::from_slice(&output.stderr).expect("JSON error");

    let log = entries(&state);
    assert_eq!(log.len(), 1, "{log:?}");
    assert_eq!(log[0]["source"], "cli");
    assert_eq!(log[0]["operation"], "install");
    assert_eq!(log[0]["code"], reported["error"]);
    assert!(log[0]["time"]
        .as_str()
        .is_some_and(|time| time.ends_with('Z')));
    assert!(!log[0]["details"].as_str().unwrap_or_default().is_empty());
    let text = fs::read_to_string(state.join("log.txt")).expect("log");
    assert!(!text.contains("SECRETKEY123"), "{text}");
}

#[test]
fn a_successful_command_writes_no_entry() {
    let temp = tempfile::tempdir().expect("temporary state");
    let state = temp.path().join("state");
    main_bucket::seed_state(&state);
    let output = cli(&state, &["game", "list"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(entries(&state).is_empty());
}
