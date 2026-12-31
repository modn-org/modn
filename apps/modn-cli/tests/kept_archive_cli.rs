#[path = "support/profile_toggle_fixture.rs"]
mod profile_toggle_fixture;

use profile_toggle_fixture::ToggleFixture;
use serde_json::{json, Value};
use std::fs;

fn install(fixture: &ToggleFixture, name: &str) -> String {
    let (report, archive) = fixture.install_file(name);
    fs::remove_file(archive).expect("the user deletes the download");
    report["id"].as_str().expect("package id").to_owned()
}

fn copies(fixture: &ToggleFixture) -> usize {
    let shown = fixture.json(&["cache", "show"]);
    let entries = shown["entries"].as_array().expect("entries");
    let local = entries.iter().filter(|entry| entry["local"] == true);
    let bytes: u64 = local
        .clone()
        .map(|entry| entry["bytes"].as_u64().expect("bytes"))
        .sum();
    let count = local.count();
    assert_eq!(shown["local_count"], count);
    assert_eq!(shown["local_bytes"], bytes);
    count
}

fn undo_newest(fixture: &ToggleFixture) {
    let history: Value = fixture.json(&["history"]);
    let id = history[0]["id"].as_str().expect("operation");
    fixture.json(&["undo", id, "--yes"]);
}

#[test]
fn a_profile_switch_and_its_way_back_restore_a_mod_from_a_file() {
    let fixture = ToggleFixture::new();
    install(&fixture, "first");
    install(&fixture, "second");
    let before = fixture.tree();
    fixture.json(&["profile", "create", "spare"]);
    let plan = fixture.json(&["profile", "switch", "spare", "--dry-run"]);
    assert_eq!(plan["unrestorable"], json!([]));

    fixture.json(&["profile", "switch", "spare", "--yes"]);
    assert_ne!(fixture.tree(), before);
    fixture.json(&["profile", "switch", "default", "--yes"]);
    assert_eq!(fixture.tree(), before);
}

#[test]
fn an_undo_brings_a_mod_from_a_file_back() {
    let fixture = ToggleFixture::new();
    let package = install(&fixture, "only");
    fixture.json(&["uninstall", &package, "--yes"]);
    undo_newest(&fixture);
    assert_eq!(fixture.shared_bytes(), b"only");
}

#[test]
fn a_needed_copy_leaves_the_cache_only_with_an_approval() {
    let fixture = ToggleFixture::new();
    install(&fixture, "only");
    assert_eq!(copies(&fixture), 1);
    let text = fixture.run(&["cache", "show"]);
    let text = String::from_utf8(text.stdout).expect("UTF-8");
    assert!(text.contains("bytes, from a file)"), "{text}");
    assert!(text.contains("Copies of archives from a file: 1 file(s)"));

    for target in ["--all", "only"] {
        let (code, message) = fixture.error(&["cache", "rm", target]);
        assert_eq!(code, "APPROVAL_REQUIRED");
        assert!(message.contains("  only unknown\n"), "{message}");
        assert!(message.contains("--yes"), "{message}");
    }
    let unused = fixture.json(&["cache", "rm", "--unused"]);
    assert_eq!(unused["entries"], json!([]));
    fixture.json(&["cache", "rm", "other"]);
    assert_eq!(copies(&fixture), 1);

    let removed = fixture.json(&["cache", "rm", "--all", "--yes"]);
    assert_eq!(removed["local_count"], 1);
    assert_eq!(copies(&fixture), 0);
}

#[test]
fn an_adopted_archive_is_kept() {
    let fixture = ToggleFixture::new();
    let (report, archive) = fixture.install_without_cache("only");
    let package = report["id"].as_str().expect("package id");
    let bytes = fixture.shared_bytes();
    fixture.json(&["uninstall", package, "--yes"]);
    let shared = fixture.game().join(profile_toggle_fixture::SHARED);
    fs::create_dir_all(shared.parent().expect("folder")).expect("folder");
    fs::write(&shared, bytes).expect("manual file");
    assert_eq!(copies(&fixture), 0);

    let path = archive.to_str().expect("archive path");
    let game = fixture.game().to_str().expect("game path");
    fixture.json(&["adopt", path, "--path", game, "--acknowledge", "--yes"]);
    assert_eq!(copies(&fixture), 1);
    let shown = fixture.json(&["cache", "show"]);
    assert_eq!(shown["entries"][0]["game_id"], "cyberpunk-2077");
}
