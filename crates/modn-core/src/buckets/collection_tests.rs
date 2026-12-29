use super::{read_collections, BucketCollection, Collection};
use crate::buckets::MEDIA_FILE_LIMIT;
use serde_json::{json, Value};
use std::fs;

fn essentials() -> Value {
    json!({
        "schema_version": 1,
        "id": "essentials",
        "game": "balatro",
        "name": "Essentials",
        "summary": "The frameworks most Balatro mods need.",
        "mods": ["lovely", "steamodded"],
        "suggest_on_first_install": true,
    })
}

fn parse(value: Value) -> anyhow::Result<Collection> {
    let collection: Collection = serde_json::from_value(value)?;
    collection.validate("balatro", "essentials")?;
    Ok(collection)
}

#[test]
fn a_valid_collection_is_accepted() {
    let collection = parse(essentials()).expect("valid collection");
    assert_eq!(collection.mods, ["lovely", "steamodded"]);
    assert!(collection.suggest_on_first_install);
    let mut quiet = essentials();
    quiet
        .as_object_mut()
        .expect("object")
        .remove("suggest_on_first_install");
    let quiet = parse(quiet).expect("the suggestion flag is optional");
    assert!(!quiet.suggest_on_first_install);
    let encoded = serde_json::to_value(&quiet).expect("encode");
    assert!(encoded.get("suggest_on_first_install").is_none());
}

#[test]
fn a_collection_image_follows_the_media_rules() {
    let image = json!({
        "url": "https://example.com/essentials.png",
        "blake3": "a".repeat(64),
        "size": 1024,
    });
    let mut collection = essentials();
    collection["image"] = image.clone();
    let parsed = parse(collection.clone()).expect("valid image");
    assert_eq!(serde_json::to_value(&parsed).expect("encode"), collection);

    for (field, value, needle) in [
        ("url", json!("http://example.com/essentials.png"), "HTTPS"),
        ("blake3", json!("A".repeat(64)), "blake3"),
        ("size", json!(0), "size"),
        ("size", json!(MEDIA_FILE_LIMIT + 1), "size"),
    ] {
        let mut broken = essentials();
        broken["image"] = image.clone();
        broken["image"][field] = value;
        let error = format!("{:#}", parse(broken).expect_err("refused"));
        assert!(error.contains(needle), "{error}");
    }

    let plain = serde_json::to_value(parse(essentials()).expect("no image")).expect("encode");
    assert!(plain.get("image").is_none());
}

#[test]
fn unknown_fields_and_pins_are_refused() {
    for (field, value) in [
        ("blake3", json!("a".repeat(64))),
        ("files", json!(["mod.zip"])),
        ("config", json!({})),
    ] {
        let mut collection = essentials();
        collection[field] = value;
        assert!(parse(collection).is_err(), "{field} must be refused");
    }
}

#[test]
fn malformed_collections_are_refused() {
    for (field, value, needle) in [
        ("schema_version", json!(2), "schema_version"),
        ("id", json!("other"), "location"),
        ("game", json!("cyberpunk-2077"), "location"),
        ("name", json!("two\nlines"), "name"),
        ("summary", json!(" "), "summary"),
        ("mods", json!([]), "mods"),
        ("mods", json!(["lovely", "lovely"]), "mods"),
        ("mods", json!(["Not An Id"]), "mods"),
    ] {
        let mut collection = essentials();
        collection[field] = value;
        let message = format!("{:#}", parse(collection).expect_err("refused"));
        assert!(message.contains(needle), "{field}: {message}");
    }
}

#[test]
fn only_main_collections_suggest() {
    let collection = parse(essentials()).expect("valid collection");
    assert!(BucketCollection::new("main".into(), collection.clone()).suggests());
    assert!(!BucketCollection::new("community".into(), collection.clone()).suggests());
    let mut quiet = collection;
    quiet.suggest_on_first_install = false;
    assert!(!BucketCollection::new("main".into(), quiet).suggests());
}

#[test]
fn a_bucket_root_yields_its_validated_collections() {
    let root = tempfile::tempdir().expect("bucket root");
    assert!(read_collections(root.path()).expect("no folder").is_empty());
    let folder = root.path().join("collections").join("balatro");
    fs::create_dir_all(&folder).expect("collection folder");
    fs::write(
        folder.join("essentials.json"),
        serde_json::to_vec(&essentials()).expect("JSON"),
    )
    .expect("collection file");
    let collections = read_collections(root.path()).expect("valid collections");
    assert_eq!(collections.len(), 1);
    assert_eq!(collections[0].id, "essentials");

    fs::write(folder.join("notes.txt"), b"x").expect("stray file");
    assert!(read_collections(root.path()).is_err());
    fs::remove_file(folder.join("notes.txt")).expect("remove stray file");
    fs::write(
        folder.join("featured.json"),
        serde_json::to_vec(&essentials()).expect("JSON"),
    )
    .expect("misplaced collection");
    let message = format!("{:#}", read_collections(root.path()).expect_err("refused"));
    assert!(message.contains("location"), "{message}");
}
