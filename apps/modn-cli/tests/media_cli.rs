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

#[test]
fn thumbnails_report_each_mod_on_its_own() {
    let fixture = fixture("https://127.0.0.1:9/shot.png");
    fixture.bucket("plain", "test-game", "wordy", ARCHIVE_PIN, &[]);
    fixture.bucket_with(
        "broken",
        "test-game",
        "offline",
        ARCHIVE_PIN,
        &[],
        json!({"media": [{"url": "https://127.0.0.1:9/gone.png", "blake3": pin(b"gone"), "size": 4}]}),
    );
    let path = media_path(&fixture);
    fs::create_dir_all(path.parent().expect("media folder")).expect("media folder");
    fs::write(&path, PNG).expect("cached file");

    let output = fixture.run(&[
        "--json",
        "media",
        "--thumbnails",
        "gallery/test-game/pictured",
        "wordy",
        "broken/test-game/offline",
        "missing",
    ]);
    assert!(output.status.success(), "{}", error(&output));
    let value: Value = serde_json::from_slice(&output.stdout).expect("JSON");
    let mods = value["mods"].as_array().expect("one result per mod");
    assert_eq!(mods.len(), 4);
    assert_eq!(mods[0]["mod"], "pictured");
    assert_eq!(mods[0]["bucket"], "gallery");
    assert_eq!(mods[0]["media"][0]["blake3"], pin(PNG));
    assert_eq!(mods[0]["error"], Value::Null);
    assert_eq!(mods[1]["media"], json!([]));
    assert_eq!(mods[1]["error"], Value::Null);
    assert_eq!(mods[2]["error"]["code"], "DOWNLOAD_FAILED");
    assert_eq!(mods[3]["target"], "missing");
    assert_eq!(mods[3]["error"]["code"], "MOD_NOT_FOUND");
}

#[test]
fn a_collection_image_comes_from_the_same_cache() {
    let fixture = fixture("https://127.0.0.1:9/shot.png");
    let folder = fixture.temp.path().join("gallery/collections/test-game");
    fs::create_dir_all(&folder).expect("collection folder");
    for (id, image) in [("framed", true), ("bare", false)] {
        let mut collection = json!({
            "schema_version": 1, "id": id, "game": "test-game", "name": "Framed",
            "summary": "Mods with pictures.", "mods": ["pictured"],
        });
        if image {
            collection["image"] = json!({"url": "https://127.0.0.1:9/card.png", "blake3": pin(PNG), "size": PNG.len()});
        }
        fs::write(
            folder.join(format!("{id}.json")),
            serde_json::to_vec(&collection).expect("JSON"),
        )
        .expect("collection file");
    }
    let path = media_path(&fixture);
    fs::create_dir_all(path.parent().expect("media folder")).expect("media folder");
    fs::write(&path, PNG).expect("cached file");

    let answer = |target: &str| {
        let output = fixture.run(&["--json", "media", "--collection", target]);
        assert!(output.status.success(), "{}", error(&output));
        serde_json::from_slice::<Value>(&output.stdout).expect("JSON")
    };
    let framed = answer("gallery/test-game/framed");
    assert_eq!(framed["collection"], "framed");
    assert_eq!(framed["bucket"], "gallery");
    assert_eq!(framed["media"][0]["type"], "image/png");
    assert_eq!(
        PathBuf::from(framed["media"][0]["path"].as_str().expect("path")),
        path
    );
    assert_eq!(answer("bare")["media"], json!([]));

    for (args, code) in [
        (
            ["--collection", "pictured"].as_slice(),
            "COLLECTION_NOT_FOUND",
        ),
        (
            ["--collection", "bare", "framed"].as_slice(),
            "--collection takes one collection",
        ),
    ] {
        let output = fixture.run(&[["--json", "media"].as_slice(), args].concat());
        assert!(!output.status.success());
        assert!(error(&output).contains(code), "{}", error(&output));
    }
}

#[test]
fn several_mods_need_the_thumbnails_option() {
    let fixture = fixture("https://127.0.0.1:9/shot.png");
    let output = fixture.run(&["--json", "media", "pictured", "pictured"]);
    assert!(!output.status.success());
    assert!(
        error(&output).contains("INVALID_ARGUMENTS"),
        "{}",
        error(&output)
    );
}
