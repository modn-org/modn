//! `modn media` returns verified cache files and never keeps unverified bytes.

#[path = "support/catalog.rs"]
mod catalog;
#[path = "support/main_bucket.rs"]
mod main_bucket;

use catalog::{error, Fixture};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n-cli-fixture-image";
const ARCHIVE_PIN: &str = "1111111111111111111111111111111111111111111111111111111111111111";

fn pin(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

fn fixture(media_url: &str) -> Fixture {
    let fixture = Fixture::new();
    fixture.bucket_with(
        "gallery",
        "test-game",
        "pictured",
        ARCHIVE_PIN,
        &[],
        json!({
            "summary": "A mod with screenshots.",
            "media": [{"url": media_url, "blake3": pin(PNG), "size": PNG.len()}],
        }),
    );
    fixture
}

fn media_path(fixture: &Fixture) -> PathBuf {
    fixture.state.join("cache").join("media").join(pin(PNG))
}

#[test]
fn a_cached_file_is_returned_without_a_download() {
    let fixture = fixture("https://127.0.0.1:9/shot.png");
    let path = media_path(&fixture);
    fs::create_dir_all(path.parent().expect("media folder")).expect("media folder");
    fs::write(&path, PNG).expect("cached file");

    let output = fixture.run(&["--json", "media", "pictured"]);
    assert!(output.status.success(), "{}", error(&output));
    let value: Value = serde_json::from_slice(&output.stdout).expect("JSON");
    assert_eq!(value["mod"], "pictured");
    let media = value["media"].as_array().expect("media list");
    assert_eq!(media.len(), 1);
    assert_eq!(media[0]["type"], "image/png");
    assert_eq!(media[0]["blake3"], pin(PNG));
    assert_eq!(
        PathBuf::from(media[0]["path"].as_str().expect("path")),
        path
    );

    let output = fixture.run(&["--json", "media", "pictured", "--index", "1"]);
    assert!(!output.status.success());
    assert!(
        error(&output).contains("INVALID_ARGUMENTS"),
        "{}",
        error(&output)
    );
}

#[test]
fn an_unreachable_source_is_a_download_failure_that_caches_nothing() {
    let fixture = fixture("https://127.0.0.1:9/shot.png");
    let output = fixture.run(&["--json", "media", "pictured"]);
    assert!(!output.status.success());
    assert!(
        error(&output).contains("DOWNLOAD_FAILED"),
        "{}",
        error(&output)
    );
    let media = fixture.state.join("cache").join("media");
    let left = fs::read_dir(&media).map_or(0, Iterator::count);
    assert_eq!(left, 0, "no partial or unverified file stays in the cache");
}
