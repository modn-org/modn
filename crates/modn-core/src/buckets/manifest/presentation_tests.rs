use super::super::PackageManifest;
use super::{MEDIA_FILE_LIMIT, MEDIA_MOD_LIMIT};
use serde_json::{json, Value};

const PIN: &str = "1111111111111111111111111111111111111111111111111111111111111111";

fn base() -> Value {
    json!({
        "schema_version": 2,
        "id": "demo",
        "game": "balatro",
        "name": "Demo",
        "version": "1.0.0",
        "archive_format": "zip",
        "blake3": PIN,
        "sources": [{"kind": "https", "url": "https://example.com/demo.zip"}]
    })
}

fn media(index: u8, size: u64) -> Value {
    json!({
        "url": format!("https://example.com/{index}.png"),
        "blake3": format!("{index:02x}").repeat(32),
        "size": size,
    })
}

fn with(fields: Value) -> Value {
    let mut manifest = base();
    let object = manifest.as_object_mut().expect("manifest object");
    for (key, value) in fields.as_object().expect("fields object") {
        object.insert(key.clone(), value.clone());
    }
    manifest
}

fn check(value: Value) -> anyhow::Result<PackageManifest> {
    let manifest: PackageManifest = serde_json::from_value(value)?;
    manifest.validate("balatro", "demo")?;
    Ok(manifest)
}

fn refusal(value: Value) -> String {
    format!("{:#}", check(value).expect_err("refused"))
}

#[test]
fn valid_metadata_is_accepted_and_kept() {
    let manifest = check(with(json!({
        "summary": "Adds a demo joker.",
        "description": "Line one.\n\tLine two.",
        "authors": ["Ada", "Grace"],
        "tags": ["jokers", "quality-of-life"],
        "media": [media(1, 1024), media(2, MEDIA_FILE_LIMIT)],
        "released_on": "2026-12-01",
        "listed_on": "2026-11-07",
    })))
    .expect("valid metadata");
    assert_eq!(manifest.summary.as_deref(), Some("Adds a demo joker."));
    assert_eq!(manifest.authors, ["Ada", "Grace"]);
    assert_eq!(manifest.tags, ["jokers", "quality-of-life"]);
    assert_eq!(manifest.media.len(), 2);
    assert_eq!(manifest.media[1].size, MEDIA_FILE_LIMIT);
    assert_eq!(manifest.released_on.as_deref(), Some("2026-12-01"));
    assert_eq!(manifest.listed_on.as_deref(), Some("2026-11-07"));
    let encoded = serde_json::to_value(&manifest).expect("encode");
    assert_eq!(encoded["released_on"], "2026-12-01");
    assert_eq!(encoded["listed_on"], "2026-11-07");
}

#[test]
fn a_malformed_date_is_refused() {
    for field in ["released_on", "listed_on"] {
        let message = refusal(with(json!({field: "2026-02-30"})));
        assert!(message.contains(field), "{message}");
    }
}

#[test]
fn a_manifest_without_metadata_stays_valid_and_unchanged() {
    let manifest = check(base()).expect("no metadata");
    assert!(manifest.summary.is_none() && manifest.media.is_empty());
    let encoded = serde_json::to_value(&manifest).expect("encode");
    for field in [
        "summary",
        "description",
        "authors",
        "tags",
        "media",
        "released_on",
        "listed_on",
    ] {
        assert!(encoded.get(field).is_none(), "{field} must stay absent");
    }
}

#[test]
fn oversized_media_is_refused() {
    let message = refusal(with(json!({"media": [media(1, MEDIA_FILE_LIMIT + 1)]})));
    assert!(message.contains("media size"), "{message}");
    let count = MEDIA_MOD_LIMIT / MEDIA_FILE_LIMIT + 1;
    let all: Vec<Value> = (1..=u8::try_from(count).expect("count"))
        .map(|index| media(index, MEDIA_FILE_LIMIT))
        .collect();
    let message = refusal(with(json!({ "media": all })));
    assert!(message.contains("total"), "{message}");
    let message = refusal(with(json!({"media": [media(1, 0)]})));
    assert!(message.contains("media size"), "{message}");
}

#[test]
fn malformed_media_is_refused() {
    let mut plain_http = media(1, 10);
    plain_http["url"] = json!("http://example.com/1.png");
    assert!(refusal(with(json!({ "media": [plain_http] }))).contains("HTTPS"));
    let mut short_pin = media(1, 10);
    short_pin["blake3"] = json!("abc");
    assert!(refusal(with(json!({ "media": [short_pin] }))).contains("blake3"));
    assert!(refusal(with(json!({"media": [media(1, 10), media(1, 20)]}))).contains("distinct"));
    let mut extra = media(1, 10);
    extra["caption"] = json!("x");
    assert!(check(with(json!({ "media": [extra] }))).is_err());
}

#[test]
fn malformed_text_metadata_is_refused() {
    for (fields, needle) in [
        (json!({"summary": "two\nlines"}), "summary"),
        (json!({"summary": "x".repeat(201)}), "summary"),
        (json!({"description": " "}), "description"),
        (json!({"authors": ["Ada", "Ada"]}), "authors"),
        (json!({"tags": ["Not An Id"]}), "tags"),
    ] {
        let message = refusal(with(fields));
        assert!(message.contains(needle), "{needle}: {message}");
    }
}
