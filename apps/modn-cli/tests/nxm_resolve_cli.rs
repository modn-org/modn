//! `modn nxm resolve` matches a link to catalog releases and hides its key (#247).

#[path = "support/git_fixture.rs"]
mod git_fixture;

#[path = "support/main_bucket.rs"]
mod main_bucket;

#[path = "support/catalog.rs"]
mod support;

use serde_json::{json, Value};
use std::fs;
use support::{error, Fixture};

const KEY: &str = "SECRETKEY123";
const EXPIRES: u64 = 4_000_000_000;

fn manifest(version: &str, file_id: u64) -> Value {
    json!({
        "schema_version": 2,
        "id": "example",
        "game": "test-game",
        "name": "Example",
        "version": version,
        "archive_format": "zip",
        "blake3": "0".repeat(64),
        "sources": [{
            "kind": "nexus",
            "game_domain": "cyberpunk2077",
            "mod_id": 6945,
            "file_id": file_id,
            "file_name": "Example.zip"
        }],
    })
}

fn fixture() -> Fixture {
    let fixture = Fixture::new();
    let root = fixture.temp.path().join("community");
    let records = root.join("mods/test-game");
    fs::create_dir_all(&records).expect("bucket directory");
    fs::write(
        root.join("bucket.json"),
        br#"{"schema_version":2,"name":"community","title":"Community"}"#,
    )
    .expect("bucket metadata");
    for (name, value) in [
        ("example.json", manifest("2.0", 222)),
        ("example@1.0.json", manifest("1.0", 111)),
    ] {
        fs::write(records.join(name), value.to_string()).expect("manifest");
    }
    let added = fixture.run_paths(&["bucket", "add", "community"], &[&root]);
    assert!(added.status.success(), "{}", error(&added));
    fixture
}

fn link(file_id: u64) -> String {
    format!("nxm://cyberpunk2077/mods/6945/files/{file_id}?key={KEY}&expires={EXPIRES}&user_id=7")
}

fn resolve(fixture: &Fixture, link: &str) -> (std::process::Output, String) {
    let output = fixture.run(&["--json", "nxm", "resolve", link]);
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!text.contains(KEY), "the key leaked: {text}");
    assert!(
        !text.contains(&EXPIRES.to_string()),
        "the expiry leaked: {text}"
    );
    (output, text)
}

#[test]
fn a_link_resolves_to_current_and_older_releases() {
    let fixture = fixture();
    let (output, text) = resolve(&fixture, &link(222));
    assert!(output.status.success(), "{text}");
    let value: Value = serde_json::from_slice(&output.stdout).expect("JSON");
    assert_eq!(
        value,
        json!({
            "game_domain": "cyberpunk2077", "mod_id": 6945, "file_id": 222,
            "game": "test-game",
            "matches": [{
                "selector": "community/test-game/example", "bucket": "community",
                "game": "test-game", "mod": "example", "version": "2.0", "current": true
            }]
        })
    );
    let (output, text) = resolve(&fixture, &link(111));
    assert!(output.status.success(), "{text}");
    let value: Value = serde_json::from_slice(&output.stdout).expect("JSON");
    assert_eq!(value["matches"][0]["version"], "1.0");
    assert_eq!(value["matches"][0]["current"], false);
}

#[test]
fn unmatched_links_resolve_as_uncataloged_and_malformed_links_fail_and_hide_the_key() {
    let fixture = fixture();
    let (output, text) = resolve(&fixture, &link(333));
    assert!(output.status.success(), "{text}");
    let value: Value = serde_json::from_slice(&output.stdout).expect("JSON");
    assert_eq!(
        value,
        json!({
            "game_domain": "cyberpunk2077", "mod_id": 6945, "file_id": 333,
            "game": null, "matches": []
        })
    );
    for bad in [
        format!("nxm://cyberpunk2077/mods/6945?key={KEY}&expires={EXPIRES}"),
        format!("https://cyberpunk2077/mods/6945/files/1?key={KEY}&expires={EXPIRES}"),
        format!("nxm://cyberpunk2077/mods/6945/files/1?key={KEY}&expires=1"),
        format!("nxm://cyberpunk2077/mods/6945/files/1?key={KEY}&expires={EXPIRES}&extra=1"),
    ] {
        let (output, text) = resolve(&fixture, &bad);
        assert!(!output.status.success(), "{text}");
        assert!(text.contains("INVALID_ARGUMENTS"), "{text}");
    }
    let log = fs::read_to_string(fixture.state.join("log.txt")).expect("diagnostics log");
    assert!(log.contains("INVALID_ARGUMENTS"), "{log}");
    assert!(!log.contains(KEY), "the key leaked into log.txt: {log}");
}
