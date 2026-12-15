//! Follow a catalog by its signer key on a local Mainline DHT testnet.

#[path = "support/catalog_authoring.rs"]
mod catalog_authoring;
#[path = "support/catalog_mirrors.rs"]
mod catalog_mirrors;
#[path = "support/main_bucket.rs"]
mod main_bucket;
#[path = "support/zip_catalog.rs"]
mod zip_catalog;
#[path = "support/zip_catalog_fixture.rs"]
mod zip_catalog_fixture;

use catalog_authoring::{path_text, run_with, stderr};
use catalog_mirrors::{keygen, pack_catalog, signed_catalog};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use zip_catalog_fixture::Fixture;

const DEAD_DHT: &str = "127.0.0.1:9";

struct Dht {
    _testnet: mainline::Testnet,
    bootstrap: String,
}

fn dht() -> Dht {
    let testnet = mainline::Testnet::builder(10).build().expect("testnet");
    let bootstrap = testnet.bootstrap.join(",");
    Dht {
        _testnet: testnet,
        bootstrap,
    }
}

/// The author keys and the folder that holds them.
struct Author {
    keys: PathBuf,
    line: String,
}

fn author(root: &Path, name: &str) -> Author {
    let keys = root.join(format!("{name}-keys"));
    keygen(&keys, name);
    let text = fs::read_to_string(keys.join(format!("{name}.pub"))).expect("public key");
    let line = text
        .lines()
        .find(|line| line.starts_with("RW"))
        .expect("key line")
        .to_owned();
    Author { keys, line }
}

/// A signed catalog whose package downloads from `files`, packed at `zip`.
fn publish(root: &Path, author: &Author, label: &str, files: &str, zip: &Path) -> PathBuf {
    let manifest = serde_json::json!({
        "archive_format": "zip",
        "blake3": "a".repeat(64),
        "dependencies": [],
        "game": "test-game",
        "id": "example",
        "name": "Example",
        "schema_version": 2,
        "sources": [{"kind": "https", "url": format!("{files}/example.zip")}],
        "version": "1.0",
    })
    .to_string();
    let key_name = author
        .keys
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_suffix("-keys"))
        .expect("key name")
        .to_owned();
    let catalog = signed_catalog(
        root,
        label,
        &author.keys,
        &key_name,
        &[("mods/test-game/example.json", &manifest)],
    );
    fs::create_dir_all(zip.parent().expect("ZIP folder")).expect("ZIP folder");
    pack_catalog(&catalog, zip);
    catalog
}

fn announce(dht: &str, author: &Author, catalog: &Path, origins: &[&str]) {
    let key_name = author
        .keys
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_suffix("-keys"))
        .expect("key name");
    let key = author.keys.join(format!("{key_name}.key"));
    let mut args = vec![
        "catalog",
        "announce",
        path_text(catalog),
        "--key",
        path_text(&key),
    ];
    for origin in origins {
        args.extend(["--origin", origin]);
    }
    let output = run_with(
        &args,
        &[
            ("MODN_TEST_DHT_BOOTSTRAP", dht),
            ("MODN_TEST_DHT_REQUEST_TIMEOUT_MS", "500"),
        ],
    );
    assert!(output.status.success(), "announce: {}", stderr(&output));
}

fn sync(fixture: &Fixture, dht: &str, extra: &[&str]) -> Output {
    let mut args = vec!["--json", "bucket", "sync", "community"];
    args.extend_from_slice(extra);
    fixture.run_env(
        &args,
        &[
            ("MODN_TEST_DHT_BOOTSTRAP", dht),
            ("MODN_TEST_DHT_REQUEST_TIMEOUT_MS", "500"),
        ],
    )
}

fn listed(fixture: &Fixture) -> Value {
    let output = fixture.success(&["--json", "bucket", "list"]);
    let value: Value = serde_json::from_str(&output).expect("bucket list JSON");
    value
        .as_array()
        .expect("bucket list")
        .iter()
        .find(|entry| entry["name"] == "community")
        .cloned()
        .expect("registered bucket")
}

fn package_url(fixture: &Fixture) -> String {
    let text = fs::read_to_string(fixture.catalog().join("mods/test-game/example.json"))
        .expect("synced manifest");
    let manifest: Value = serde_json::from_str(&text).expect("manifest JSON");
    manifest["sources"][0]["url"]
        .as_str()
        .expect("source URL")
        .to_owned()
}

fn followed_state_path(fixture: &Fixture) -> PathBuf {
    fixture
        .registration()
        .parent()
        .and_then(Path::parent)
        .expect("bucket root")
        .join("followed/community.json")
}

fn followed_record(fixture: &Fixture) -> String {
    let state: Value =
        serde_json::from_slice(&fs::read(followed_state_path(fixture)).expect("followed state"))
            .expect("followed JSON");
    state["record"].as_str().expect("stored record").to_owned()
}

#[test]
fn a_user_follows_the_signer_key_when_the_author_moves_every_host() {
    let dht = dht();
    let fixture = Fixture::new();
    let root = fixture.temp.path();
    let author = author(root, "author");
    let old_zip = root.join("old-host/community.zip");
    let first = publish(
        root,
        &author,
        "first",
        "https://old-files.example",
        &old_zip,
    );
    announce(&dht.bootstrap, &author, &first, &[path_text(&old_zip)]);

    let synced = sync(&fixture, &dht.bootstrap, &["--key", &author.line]);
    assert!(synced.status.success(), "{}", stderr(&synced));
    let entry = listed(&fixture);
    assert_eq!(entry["primary"]["url"], path_text(&old_zip));
    assert_eq!(entry["origin_source"], "dht");
    assert!(entry["followed_key"].is_string(), "{entry}");
    assert_eq!(
        package_url(&fixture),
        "https://old-files.example/example.zip"
    );

    let new_zip = root.join("new-host/community.zip");
    let second = publish(
        root,
        &author,
        "second",
        "https://new-files.example",
        &new_zip,
    );
    fs::remove_file(&old_zip).expect("retire the old host");
    announce(&dht.bootstrap, &author, &second, &[path_text(&new_zip)]);

    let moved = sync(&fixture, &dht.bootstrap, &[]);
    assert!(moved.status.success(), "{}", stderr(&moved));
    assert!(
        stderr(&moved).contains("looking up the signed record"),
        "{}",
        stderr(&moved)
    );
    let entry = listed(&fixture);
    assert_eq!(entry["primary"]["url"], path_text(&new_zip));
    assert_eq!(entry["origin_source"], "dht");
    assert_eq!(
        package_url(&fixture),
        "https://new-files.example/example.zip"
    );
}

#[test]
fn a_host_that_serves_another_digest_than_the_record_is_refused() {
    let dht = dht();
    let fixture = Fixture::new();
    let root = fixture.temp.path();
    let author = author(root, "author");
    let zip = root.join("host/community.zip");
    let first = publish(root, &author, "first", "https://files.example", &zip);
    announce(&dht.bootstrap, &author, &first, &[path_text(&zip)]);
    publish(root, &author, "stale", "https://other-files.example", &zip);

    let refused = sync(&fixture, &dht.bootstrap, &["--key", &author.line]);

    assert!(!refused.status.success());
    assert!(
        stderr(&refused).contains("DIGEST_MISMATCH"),
        "{}",
        stderr(&refused)
    );
    assert!(!fixture.registration().exists());
}

#[test]
fn a_registered_host_signed_by_another_key_is_refused() {
    let dht = dht();
    let fixture = Fixture::new();
    let root = fixture.temp.path();
    let forger = author(root, "forger");
    let author = author(root, "author");
    let zip = root.join("host/community.zip");
    publish(root, &forger, "forged", "https://files.example", &zip);

    let refused = sync(
        &fixture,
        &dht.bootstrap,
        &["--key", &author.line, "--source", path_text(&zip)],
    );

    assert!(!refused.status.success());
    assert!(
        stderr(&refused).contains("BUCKET_FINGERPRINT_MISMATCH"),
        "{}",
        stderr(&refused)
    );
    assert!(!fixture.registration().exists());
}

#[test]
fn the_registered_host_serves_first_and_an_offline_sync_keeps_the_registration() {
    let dht = dht();
    let fixture = Fixture::new();
    let root = fixture.temp.path();
    let author = author(root, "author");
    let zip = root.join("host/community.zip");
    let first = publish(root, &author, "first", "https://files.example", &zip);
    announce(&dht.bootstrap, &author, &first, &[path_text(&zip)]);
    let followed = sync(&fixture, &dht.bootstrap, &["--key", &author.line]);
    assert!(followed.status.success(), "{}", stderr(&followed));

    let without_dht = sync(&fixture, DEAD_DHT, &[]);
    assert!(without_dht.status.success(), "{}", stderr(&without_dht));
    assert!(
        !stderr(&without_dht).contains("DHT"),
        "{}",
        stderr(&without_dht)
    );

    fs::remove_file(&zip).expect("take the host offline");
    let before = fs::read(fixture.registration()).expect("registration");
    let offline = sync(&fixture, DEAD_DHT, &[]);

    assert!(!offline.status.success());
    let message = stderr(&offline);
    assert!(message.contains("CATALOG_UNREACHABLE"), "{message}");
    assert!(
        message.contains("previous registration and catalog were kept"),
        "{message}"
    );
    assert_eq!(
        fs::read(fixture.registration()).expect("registration"),
        before
    );
    assert_eq!(listed(&fixture)["origin_source"], "dht");
}

#[test]
fn a_second_user_republishes_the_record_unchanged_on_another_dht() {
    let first_dht = dht();
    let second_dht = dht();
    let fixture = Fixture::new();
    let root = fixture.temp.path();
    let author = author(root, "author");
    let zip = root.join("host/community.zip");
    let catalog = publish(root, &author, "first", "https://files.example", &zip);
    announce(&first_dht.bootstrap, &author, &catalog, &[path_text(&zip)]);
    let followed = sync(
        &fixture,
        &first_dht.bootstrap,
        &["--key", &author.line, "--republish"],
    );
    assert!(followed.status.success(), "{}", stderr(&followed));

    let republished = sync(&fixture, &second_dht.bootstrap, &[]);
    assert!(republished.status.success(), "{}", stderr(&republished));
    assert!(
        stderr(&republished).contains("Republished"),
        "{}",
        stderr(&republished)
    );

    let other = Fixture::new();
    let found = sync(&other, &second_dht.bootstrap, &["--key", &author.line]);
    assert!(found.status.success(), "{}", stderr(&found));
    assert_eq!(followed_record(&other), followed_record(&fixture));
    let value: Value = serde_json::from_slice(&found.stdout).expect("sync JSON");
    assert_eq!(value["republish"], false);
}

#[test]
fn a_record_with_an_invalid_fallback_host_is_refused_before_adoption() {
    let dht = dht();
    let fixture = Fixture::new();
    let root = fixture.temp.path();
    let author = author(root, "author");
    let old_zip = root.join("old-host/community.zip");
    let first = publish(
        root,
        &author,
        "first",
        "https://old-files.example",
        &old_zip,
    );
    announce(&dht.bootstrap, &author, &first, &[path_text(&old_zip)]);
    let followed = sync(&fixture, &dht.bootstrap, &["--key", &author.line]);
    assert!(followed.status.success(), "{}", stderr(&followed));
    let before = fs::read(fixture.registration()).expect("registration");

    let new_zip = root.join("new-host/community.zip");
    let second = publish(
        root,
        &author,
        "second",
        "https://new-files.example",
        &new_zip,
    );
    announce(
        &dht.bootstrap,
        &author,
        &second,
        &[path_text(&new_zip), "http://mirror.example/community.zip"],
    );
    fs::remove_file(&old_zip).expect("retire the old host");

    let refused = sync(&fixture, &dht.bootstrap, &[]);

    assert!(!refused.status.success());
    let message = stderr(&refused);
    assert!(message.contains("CATALOG_RECORD_INVALID"), "{message}");
    assert_eq!(
        fs::read(fixture.registration()).expect("registration"),
        before,
        "the invalid record changed the live registration"
    );
    assert_eq!(listed(&fixture)["primary"]["url"], path_text(&old_zip));
}

#[test]
fn a_failed_followed_state_write_leaves_no_unpinned_registration() {
    let dht = dht();
    let fixture = Fixture::new();
    let root = fixture.temp.path();
    let author = author(root, "author");
    let zip = root.join("host/community.zip");
    let catalog = publish(root, &author, "first", "https://files.example", &zip);
    announce(&dht.bootstrap, &author, &catalog, &[path_text(&zip)]);
    let blocked = followed_state_path(&fixture);
    fs::create_dir_all(&blocked).expect("block the followed key file");

    let refused = sync(
        &fixture,
        &dht.bootstrap,
        &["--key", &author.line, "--source", path_text(&zip)],
    );

    assert!(!refused.status.success());
    let message = stderr(&refused);
    assert!(
        message.contains("cannot store the followed key of catalog community"),
        "{message}"
    );
    assert!(
        !fixture.registration().exists(),
        "a failed followed-state write left an unpinned registration"
    );
}
