#[path = "support/main_bucket.rs"]
mod main_bucket;

#[path = "support/catalog.rs"]
mod support;

#[path = "support/undo.rs"]
mod undo;

use serde_json::{json, Value};
use std::fs;
use support::Fixture;
use undo::{archive, cache, history, https, id_of, install, json_of, manifest_extra};

fn publish(fixture: &Fixture, id: &str, file: &str, dependencies: &[&str]) {
    let (path, hash) = archive(fixture, id, &[(file, id)]);
    let url = format!("https://example.invalid/{id}.zip");
    let extra = json!({ "dependencies": dependencies });
    manifest_extra(fixture, id, "1.0", &hash, https(&url), extra);
    cache(fixture, id, "1.0", &url, &path);
}

fn fixture() -> Fixture {
    let fixture = Fixture::new();
    fixture.bucket("deps", "test-game", "seed", &"a".repeat(64), &[]);
    fixture.register();
    fixture
}

fn refused(fixture: &Fixture, args: &[&str], code: &str, reason: &str) {
    let output = fixture.run(args);
    assert!(!output.status.success(), "{args:?} must fail");
    let report: Value = serde_json::from_slice(&output.stderr).expect("JSON error");
    assert_eq!(report["error"], code, "{report}");
    let message = report["message"].as_str().expect("message");
    assert!(message.contains(reason), "{message}");
}

#[cfg(target_os = "linux")]
fn addons(fixture: &Fixture) -> Vec<String> {
    fs::read_dir(fixture.game.join("addons"))
        .expect("addons")
        .map(|entry| {
            let entry = entry.expect("entry");
            entry.file_name().to_string_lossy().into_owned()
        })
        .collect()
}

#[test]
fn undo_dry_run_names_the_blocker_of_the_restore() {
    let fixture = fixture();
    publish(&fixture, "example", "own.plugin", &[]);
    json_of(&install(&fixture, "example", &[]));
    json_of(&fixture.run(&["--json", "uninstall", "example", "--yes"]));
    let target = id_of(&history(&fixture)[0]);
    fs::create_dir_all(fixture.game.join("addons")).expect("folder");
    let user = fixture.game.join("addons/own.plugin");
    fs::write(&user, "user").expect("user file");

    for mode in ["--dry-run", "--yes"] {
        let args = ["--json", "undo", &target, mode];
        refused(&fixture, &args, "PLAN_BLOCKED", "EXISTING_FILE");
    }
    assert_eq!(fs::read_to_string(&user).expect("user file"), "user");
}

#[cfg(target_os = "linux")]
#[test]
fn undo_dry_run_counts_a_claim_whose_file_is_gone() {
    let fixture = fixture();
    publish(&fixture, "example", "Foo/a.plugin", &[]);
    publish(&fixture, "other", "foo/b.plugin", &[]);
    json_of(&install(&fixture, "example", &[]));
    json_of(&fixture.run(&["--json", "uninstall", "example", "--yes"]));
    let target = id_of(&history(&fixture)[0]);
    json_of(&install(&fixture, "other", &[]));
    fs::remove_dir_all(fixture.game.join("addons")).expect("remove by hand");

    for mode in ["--dry-run", "--yes"] {
        let args = ["--json", "undo", &target, mode];
        refused(&fixture, &args, "PLAN_BLOCKED", "CASE_COLLISION");
    }
}

#[test]
fn undo_takes_a_shared_file_back_only_from_intact_bytes() {
    let fixture = fixture();
    publish(&fixture, "below", "shared.plugin", &[]);
    publish(&fixture, "above", "shared.plugin", &[]);
    json_of(&install(&fixture, "below", &[]));
    json_of(&install(&fixture, "above", &[]));
    let shared = fixture.game.join("addons/shared.plugin");
    let written = || fs::read_to_string(&shared).expect("shared file");
    assert_eq!(written(), "above");
    json_of(&fixture.run(&["--json", "uninstall", "above", "--yes"]));
    assert_eq!(written(), "below");
    let target = id_of(&history(&fixture)[0]);

    for mode in ["--dry-run", "--yes"] {
        let args = ["--json", "undo", &target, mode];
        fs::write(&shared, "edited").expect("edit");
        refused(&fixture, &args, "CONFLICT", "owned file changed");
        assert_eq!(written(), "edited");
        fs::remove_file(&shared).expect("remove by hand");
        refused(&fixture, &args, "CONFLICT", "owned file is missing");
        assert!(!shared.exists());
    }
    fs::write(&shared, "below").expect("the recorded bytes");
    json_of(&fixture.run(&["--json", "undo", &target, "--dry-run"]));
    assert_eq!(written(), "below");
    json_of(&fixture.run(&["--json", "undo", &target, "--yes"]));
    assert_eq!(written(), "above");
    json_of(&fixture.run(&["--json", "uninstall", "above", "--yes"]));
    assert_eq!(written(), "below");
}

#[test]
fn undo_names_the_shared_file_that_a_removed_mod_did_not_win() {
    let fixture = fixture();
    publish(&fixture, "below", "shared.plugin", &[]);
    publish(&fixture, "above", "shared.plugin", &[]);
    json_of(&install(&fixture, "below", &[]));
    json_of(&install(&fixture, "above", &[]));
    json_of(&fixture.run(&["--json", "uninstall", "below", "--yes"]));
    let target = id_of(&history(&fixture)[0]);

    for mode in ["--dry-run", "--yes"] {
        let args = ["--json", "undo", &target, mode];
        refused(
            &fixture,
            &args,
            "UNDO_FAILED",
            "had priority for addons/shared.plugin",
        );
    }
    let shared = fixture.game.join("addons/shared.plugin");
    assert_eq!(fs::read_to_string(shared).expect("shared file"), "above");

    json_of(&fixture.run(&["--json", "uninstall", "above", "--yes"]));
    for mode in ["--dry-run", "--yes"] {
        let args = ["--json", "undo", &target, mode];
        let reason = "does not hold addons/shared.plugin, because another mod";
        refused(&fixture, &args, "UNDO_FAILED", reason);
    }
}

#[test]
fn a_blocked_update_names_its_blocker() {
    let fixture = fixture();
    publish(&fixture, "example", "own.plugin", &[]);
    json_of(&install(&fixture, "example", &[]));
    let (path, hash) = archive(
        &fixture,
        "example-2",
        &[("own.plugin", "2"), ("new.plugin", "2")],
    );
    let url = "https://example.invalid/example-2.zip";
    manifest_extra(&fixture, "example", "2.0", &hash, https(url), json!({}));
    cache(&fixture, "example", "2.0", url, &path);
    let user = fixture.game.join("addons/new.plugin");
    fs::write(&user, "user").expect("user file");

    let args = ["--json", "update", "example", "--yes"];
    refused(&fixture, &args, "PLAN_BLOCKED", "EXISTING_FILE");
    assert_eq!(fs::read_to_string(&user).expect("user file"), "user");
}

#[cfg(target_os = "linux")]
#[test]
fn enable_and_switch_refuse_a_second_spelling_of_a_user_folder() {
    let fixture = fixture();
    publish(&fixture, "example", "Foo/a.plugin", &[]);
    json_of(&install(&fixture, "example", &[]));
    json_of(&fixture.run(&["--json", "profile", "create", "other"]));
    let packages = json_of(&fixture.run(&["--json", "list"]));
    let id = packages[0]["id"].as_str().expect("package ID");
    json_of(&fixture.run(&["--json", "profile", "switch", "other", "--yes"]));
    let owned = fixture.game.join("addons/Foo");
    let user = fixture.game.join("addons/foo");
    let _ = fs::remove_dir(&owned);
    fs::create_dir_all(&user).expect("user folder");
    fs::write(user.join("mine.txt"), "user").expect("user file");

    for mode in ["--dry-run", "--yes"] {
        let args = ["--json", "profile", "switch", "default", mode];
        refused(&fixture, &args, "CONFLICT", "CASE_COLLISION");
    }
    assert_eq!(addons(&fixture), ["foo"]);

    fs::remove_dir_all(&user).expect("clear");
    json_of(&fixture.run(&["--json", "profile", "switch", "default", "--yes"]));
    json_of(&fixture.run(&["--json", "profile", "disable", id, "--yes"]));
    let _ = fs::remove_dir(&owned);
    fs::create_dir_all(&user).expect("user folder");
    for mode in ["--dry-run", "--yes"] {
        let args = ["--json", "profile", "enable", id, mode];
        refused(&fixture, &args, "CONFLICT", "CASE_COLLISION");
    }
    assert_eq!(addons(&fixture), ["foo"]);
}

#[cfg(target_os = "linux")]
#[test]
fn a_stack_with_two_spellings_is_blocked_in_the_dry_run_too() {
    let fixture = fixture();
    publish(&fixture, "base", "Foo/a.plugin", &[]);
    publish(&fixture, "top", "foo/b.plugin", &["base"]);

    let preview = json_of(&fixture.run(&["--json", "install", "top", "--dry-run"]));

    assert!(preview.to_string().contains("CASE_COLLISION"), "{preview}");
    let args = ["--json", "install", "top", "--yes"];
    refused(&fixture, &args, "PLAN_BLOCKED", "CASE_COLLISION");
    assert!(!fixture.game.join("addons").exists());
}
