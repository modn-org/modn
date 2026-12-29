#[path = "support/main_bucket.rs"]
mod main_bucket;

#[path = "support/catalog.rs"]
mod support;

#[path = "support/undo.rs"]
mod undo;

use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use support::{error, Fixture};
use undo::{archive, cache, https, install, json_of, manifest};

const EMPTY: [&str; 0] = [];

fn publish(fixture: &Fixture, id: &str, version: &str, files: &[(&str, &str)]) -> PathBuf {
    let (path, hash) = archive(fixture, &format!("{id}-{version}"), files);
    let url = format!("https://example.invalid/{id}-{version}.zip");
    manifest(fixture, id, version, &hash, https(&url));
    cache(fixture, id, version, &url, &path);
    path
}

fn installed(releases: &[(&str, &[(&str, &str)])]) -> Fixture {
    let fixture = Fixture::new();
    fixture.bucket("deps", "test-game", "seed", &"a".repeat(64), &[]);
    fixture.register();
    for (id, files) in releases {
        publish(&fixture, id, "1.0", files);
        let result = install(&fixture, id, &[]);
        assert!(result.status.success(), "{}", error(&result));
    }
    fixture
}

fn preview(fixture: &Fixture, id: &str) -> Value {
    let result = fixture.run(&["--json", "update", id, "--dry-run"]);
    assert!(result.status.success(), "{}", error(&result));
    json_of(&result)
}

fn update(fixture: &Fixture, id: &str) {
    let result = fixture.run(&["--json", "update", id, "--yes"]);
    assert!(result.status.success(), "{}", error(&result));
}

fn package_id(fixture: &Fixture, id: &str) -> String {
    let packages = json_of(&fixture.run(&["--json", "list"]));
    packages
        .as_array()
        .expect("packages")
        .iter()
        .find(|package| package["catalog"]["mod_id"] == id)
        .and_then(|package| package["id"].as_str())
        .expect("package ID")
        .to_owned()
}

fn addon(fixture: &Fixture, name: &str) -> Option<String> {
    fs::read_to_string(fixture.game.join("addons").join(name)).ok()
}

#[test]
fn dry_run_lists_a_shadowed_file_as_a_claim() {
    let fixture = installed(&[
        ("below", &[("shared.plugin", "below"), ("own.plugin", "v1")]),
        ("top", &[("shared.plugin", "top")]),
    ]);
    publish(
        &fixture,
        "below",
        "2.0",
        &[("shared.plugin", "v2"), ("own.plugin", "v2")],
    );

    let report = preview(&fixture, "below");

    assert_eq!(report["files"]["claimed"], json!(["addons/shared.plugin"]));
    assert_eq!(report["files"]["replaced"], json!(["addons/own.plugin"]));
    for unchanged in ["added", "removed", "restored"] {
        assert_eq!(report["files"][unchanged], json!(EMPTY), "{unchanged}");
    }
    assert_eq!(report["plan"]["overrides"], json!(EMPTY));
    update(&fixture, "below");
    assert_eq!(addon(&fixture, "shared.plugin").as_deref(), Some("top"));
    assert_eq!(addon(&fixture, "own.plugin").as_deref(), Some("v2"));
}

#[test]
fn dry_run_lists_a_dropped_file_as_restored() {
    let fixture = installed(&[
        (
            "below",
            &[("shared.plugin", "below"), ("other.plugin", "below")],
        ),
        ("top", &[("shared.plugin", "top"), ("own.plugin", "v1")]),
    ]);
    publish(&fixture, "top", "2.0", &[("other.plugin", "v2")]);

    let report = preview(&fixture, "top");

    assert_eq!(report["files"]["restored"], json!(["addons/shared.plugin"]));
    assert_eq!(report["files"]["removed"], json!(["addons/own.plugin"]));
    assert_eq!(report["files"]["replaced"], json!(["addons/other.plugin"]));
    for unchanged in ["added", "claimed"] {
        assert_eq!(report["files"][unchanged], json!(EMPTY), "{unchanged}");
    }
    update(&fixture, "top");
    assert_eq!(addon(&fixture, "shared.plugin").as_deref(), Some("below"));
    assert_eq!(addon(&fixture, "own.plugin"), None);
    assert_eq!(addon(&fixture, "other.plugin").as_deref(), Some("v2"));
}

#[test]
fn a_disabled_package_updates_beside_a_user_file() {
    let fixture = installed(&[("example", &[("own.plugin", "v1")])]);
    let id = package_id(&fixture, "example");
    let disabled = fixture.run(&["profile", "disable", &id, "--yes"]);
    assert!(disabled.status.success(), "{}", error(&disabled));
    fs::create_dir_all(fixture.game.join("addons")).expect("folder");
    fs::write(fixture.game.join("addons/own.plugin"), "user").expect("user file");
    publish(&fixture, "example", "2.0", &[("own.plugin", "v2")]);

    let report = preview(&fixture, "example");

    assert_eq!(report["plan"]["blockers"], json!(EMPTY));
    assert_eq!(report["files"]["claimed"], json!(["addons/own.plugin"]));
    for unchanged in ["added", "removed", "replaced", "restored"] {
        assert_eq!(report["files"][unchanged], json!(EMPTY), "{unchanged}");
    }
    update(&fixture, "example");
    assert_eq!(addon(&fixture, "own.plugin").as_deref(), Some("user"));
}

#[test]
fn dry_run_lists_a_file_lost_to_a_new_priority_as_claimed_and_restored() {
    let fixture = installed(&[
        ("below", &[("shared.plugin", "below")]),
        ("top", &[("shared.plugin", "top"), ("own.plugin", "v1")]),
    ]);
    let below = package_id(&fixture, "below");
    let raised = fixture.run(&["profile", "priority", &below, "--rank", "1"]);
    assert!(raised.status.success(), "{}", error(&raised));
    assert_eq!(addon(&fixture, "shared.plugin").as_deref(), Some("top"));
    publish(
        &fixture,
        "top",
        "2.0",
        &[("shared.plugin", "v2"), ("own.plugin", "v2")],
    );

    let report = preview(&fixture, "top");

    for both in ["claimed", "restored"] {
        assert_eq!(
            report["files"][both],
            json!(["addons/shared.plugin"]),
            "{both}"
        );
    }
    assert_eq!(report["files"]["replaced"], json!(["addons/own.plugin"]));
    update(&fixture, "top");
    assert_eq!(addon(&fixture, "shared.plugin").as_deref(), Some("below"));
}

#[test]
fn an_update_that_adds_a_path_of_a_user_file_is_blocked() {
    let fixture = installed(&[("example", &[("own.plugin", "v1")])]);
    fs::write(fixture.game.join("addons/new.plugin"), "user").expect("user file");
    publish(
        &fixture,
        "example",
        "2.0",
        &[("own.plugin", "v2"), ("new.plugin", "v2")],
    );

    let report = preview(&fixture, "example");

    let blockers = report["plan"]["blockers"].as_array().expect("blockers");
    assert!(
        blockers
            .iter()
            .any(|blocker| blocker["code"] == "EXISTING_FILE"),
        "{blockers:?}"
    );
    let result = fixture.run(&["--json", "update", "example", "--yes"]);
    assert!(!result.status.success());
    assert_eq!(addon(&fixture, "new.plugin").as_deref(), Some("user"));
    assert_eq!(addon(&fixture, "own.plugin").as_deref(), Some("v1"));
}
