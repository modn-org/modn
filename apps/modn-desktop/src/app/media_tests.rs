use super::{MEDIA_BASE, MediaFiles};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n-desktop-fixture";

fn unique_folder() -> PathBuf {
    static SEQUENCE: AtomicU64 = AtomicU64::new(1);
    let folder = std::env::temp_dir().join(format!(
        "modn-desktop-media-{}-{}",
        std::process::id(),
        SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir(&folder).expect("create the disposable media folder");
    folder
}

fn pin(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

fn accepted(files: &MediaFiles, path: &Path, bytes: &[u8]) -> serde_json::Value {
    files
        .accept(&json!({
            "mod": "pictured",
            "media": [{
                "index": 0,
                "url": "https://example.com/shot.png",
                "blake3": pin(bytes),
                "size": bytes.len(),
                "type": "image/png",
                "path": path,
            }],
        }))
        .expect("accepted")
}

#[test]
fn a_verified_file_is_served_with_its_type() {
    let temp = unique_folder();
    let path = temp.join(pin(PNG));
    fs::write(&path, PNG).expect("cache file");
    let files = MediaFiles::default();
    let list = accepted(&files, &path, PNG);
    let src = format!("{MEDIA_BASE}{}", pin(PNG));
    assert_eq!(list, json!([{"index": 0, "src": src, "type": "image/png"}]));

    let response = files.load("GET", &format!("/{}", pin(PNG)));
    assert_eq!(response.status, 200);
    assert_eq!(response.content_type, Some("image/png"));
    assert_eq!(response.body, PNG);
    let http = response.into_http();
    assert_eq!(http.headers()["X-Content-Type-Options"], "nosniff");
    assert!(http.headers().get("Access-Control-Allow-Origin").is_none());
}

#[test]
fn only_files_the_cli_returned_are_served() {
    let temp = unique_folder();
    let path = temp.join(pin(PNG));
    fs::write(&path, PNG).expect("cache file");
    let files = MediaFiles::default();
    assert_eq!(files.load("GET", &format!("/{}", pin(PNG))).status, 404);
    accepted(&files, &path, PNG);
    assert_eq!(files.load("POST", &format!("/{}", pin(PNG))).status, 405);
    assert_eq!(files.load("GET", "/../secret").status, 404);
}

#[test]
fn a_changed_or_unsupported_file_is_not_served() {
    let temp = unique_folder();
    let path = temp.join(pin(PNG));
    fs::write(&path, PNG).expect("cache file");
    let files = MediaFiles::default();
    accepted(&files, &path, PNG);
    let mut changed = PNG.to_vec();
    changed[10] ^= 1;
    fs::write(&path, changed).expect("changed file");
    assert_eq!(files.load("GET", &format!("/{}", pin(PNG))).status, 404);

    let script = b"<svg onload=alert(1)>";
    let other = temp.join(pin(script));
    fs::write(&other, script).expect("script file");
    accepted(&files, &other, script);
    assert_eq!(files.load("GET", &format!("/{}", pin(script))).status, 404);
}

#[test]
fn a_malformed_answer_is_refused() {
    let files = MediaFiles::default();
    for answer in [
        json!({}),
        json!({"media": [{"blake3": "abc", "path": "C:/cache/abc"}]}),
        json!({"media": [{"blake3": "a".repeat(64), "path": "relative/path"}]}),
    ] {
        assert!(files.accept(&answer).is_err(), "{answer}");
    }
}

#[test]
fn a_thumbnail_answer_keeps_the_mods_with_a_verified_file() {
    let temp = unique_folder();
    let path = temp.join(pin(PNG));
    fs::write(&path, PNG).expect("cache file");
    let files = MediaFiles::default();
    let answer = files
        .accept_thumbnails(&json!({"mods": [
            {
                "target": "main/demo/pictured",
                "bucket": "main",
                "mod": "pictured",
                "media": [{"index": 0, "blake3": pin(PNG), "type": "image/png", "path": path}],
                "error": null,
            },
            {
                "target": "main/demo/offline",
                "bucket": "main",
                "mod": "offline",
                "media": [],
                "error": {"code": "DOWNLOAD_FAILED", "message": "timeout"},
            },
        ]}))
        .expect("accepted");
    let src = format!("{MEDIA_BASE}{}", pin(PNG));
    assert_eq!(
        answer,
        json!([{"bucket": "main", "modId": "pictured", "src": src}])
    );
    assert_eq!(files.load("GET", &format!("/{}", pin(PNG))).status, 200);
}

#[test]
fn an_online_image_is_served_by_the_digest_of_its_bytes() {
    let temp = unique_folder();
    let path = temp.join("name-of-the-address");
    fs::write(&path, PNG).expect("cache file");
    let url = "https://ccdn.thunderstore.io/boats.png";
    let files = MediaFiles::default();
    let answer = json!({"images": [
        {"url": url, "id": "a", "path": path, "type": "image/png", "error": null},
        {"url": "https://example.com/no.png", "error": {"code": "PROVIDER_UNAVAILABLE"}},
        {"url": "https://example.com/gone.png", "path": temp.join("gone"), "error": null},
        {"url": "https://example.com/near.png", "path": "Cargo.toml", "error": null},
    ]});
    let src = format!("{MEDIA_BASE}{}", pin(PNG));
    assert_eq!(
        files.accept_online(&answer).expect("accepted"),
        json!([{"url": url, "src": src}])
    );
    let request = format!("/{}", pin(PNG));
    assert_eq!(files.load("GET", &request).body, PNG);

    fs::write(&path, b"\x89PNG\r\n\x1a\n-other").expect("a new image at the address");
    assert_eq!(files.load("GET", &request).status, 404);
    assert!(files.accept_online(&json!({})).is_err());
}
