#[path = "support/catalog.rs"]
mod catalog;
#[path = "support/main_bucket.rs"]
mod main_bucket;

use catalog::{error, Fixture};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

const ARCHIVE_PIN: &str = "1111111111111111111111111111111111111111111111111111111111111111";

fn image() -> Value {
    json!({"url": "https://example.com/card.png", "blake3": ARCHIVE_PIN, "size": 1024})
}

fn write_collection(bucket: &Path, game: &str, id: &str, mods: &[&str], image: Option<Value>) {
    let folder = bucket.join("collections").join(game);
    fs::create_dir_all(&folder).expect("collection folder");
    let mut collection = json!({
        "schema_version": 1, "id": id, "game": game, "name": "Essentials",
        "summary": "Frameworks first.", "mods": mods, "suggest_on_first_install": true,
    });
    if let Some(image) = image {
        collection["image"] = image;
    }
    fs::write(
        folder.join(format!("{id}.json")),
        serde_json::to_vec(&collection).expect("JSON"),
    )
    .expect("collection file");
}

fn json_of(fixture: &Fixture, args: &[&str]) -> Value {
    let output = fixture.run(args);
    assert!(output.status.success(), "{}", error(&output));
    serde_json::from_slice(&output.stdout).expect("JSON")
}

#[test]
fn only_main_collections_are_suggested() {
    let fixture = Fixture::new();
    write_collection(
        &fixture.state.join("buckets/main"),
        "balatro",
        "essentials",
        &["lovely", "steamodded"],
        Some(image()),
    );
    fixture.bucket_with(
        "community",
        "test-game",
        "helper",
        ARCHIVE_PIN,
        &[],
        json!({}),
    );
    write_collection(
        &fixture.temp.path().join("community"),
        "test-game",
        "starter",
        &["helper", "absent"],
        None,
    );

    let list = json_of(&fixture, &["--json", "collection", "list"]);
    let list = list.as_array().expect("list");
    let suggested = |bucket: &str| {
        list.iter()
            .find(|item| item["bucket"] == bucket)
            .unwrap_or_else(|| panic!("{bucket} collection listed"))["suggested"]
            .clone()
    };
    assert_eq!(suggested("main"), true);
    let image_of = |bucket: &str| {
        list.iter()
            .find(|item| item["bucket"] == bucket)
            .and_then(|item| item.get("image"))
    };
    assert_eq!(image_of("main"), Some(&image()));
    assert_eq!(image_of("community"), Some(&Value::Null));
    assert_eq!(suggested("community"), false, "other buckets never suggest");

    let main = json_of(
        &fixture,
        &["--json", "collection", "show", "main/balatro/essentials"],
    );
    let ids: Vec<&str> = main["mods"]
        .as_array()
        .expect("mods")
        .iter()
        .map(|member| member["id"].as_str().expect("id"))
        .collect();
    assert_eq!(ids, ["lovely", "steamodded"]);
    assert_eq!(main["missing"], json!([]));

    let starter = json_of(&fixture, &["--json", "collection", "show", "starter"]);
    assert_eq!(starter["mods"][0]["id"], "helper");
    assert_eq!(starter["missing"], json!(["absent"]));
}

#[test]
fn an_unknown_or_malformed_collection_is_refused() {
    let fixture = Fixture::new();
    let output = fixture.run(&["--json", "collection", "show", "nothing"]);
    assert!(!output.status.success());
    assert!(
        error(&output).contains("COLLECTION_NOT_FOUND"),
        "{}",
        error(&output)
    );

    let folder = fixture.state.join("buckets/main/collections/balatro");
    fs::create_dir_all(&folder).expect("collection folder");
    fs::write(
        folder.join("broken.json"),
        br#"{"schema_version":1,"id":"broken","game":"balatro","name":"B","summary":"S","mods":["lovely"],"pins":[]}"#,
    )
    .expect("collection file");
    let output = fixture.run(&["--json", "collection", "list"]);
    assert!(!output.status.success(), "an unknown field is refused");
}
