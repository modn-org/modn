use super::run;
use crate::download::TEST_RESPONSES;
use modn_core::buckets::{PackageManifest, MEDIA_FILE_LIMIT};
use modn_core::error::{code_of, ErrorCode};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

const URL: &str = "https://example.com/shot.png";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n-fixture-image-bytes";
const MANIFEST: &str = r#"{
  "schema_version": 2,
  "id": "top",
  "game": "test-game",
  "name": "Top",
  "version": "1.0.0",
  "sources": [
    {
      "kind": "git",
      "repository": "owner/repo",
      "commit": "0123456789012345678901234567890123456789"
    }
  ],
  "redistributable": false,
  "dependencies": []
}
"#;

struct Fixture {
    _directory: tempfile::TempDir,
    manifest: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().expect("directory");
        let manifest = directory.path().join("top.json");
        fs::write(&manifest, MANIFEST).expect("manifest");
        Self {
            _directory: directory,
            manifest,
        }
    }

    fn pin(&self, url: &str, body: &[u8], dry_run: bool) -> anyhow::Result<()> {
        let responses = BTreeMap::from([(url.to_owned(), body.to_vec())]);
        TEST_RESPONSES.with(|slot| *slot.borrow_mut() = Some(responses));
        let result = run(&self.manifest, url, dry_run, true);
        TEST_RESPONSES.with(|slot| *slot.borrow_mut() = None);
        result
    }

    fn text(&self) -> String {
        fs::read_to_string(&self.manifest).expect("manifest text")
    }
}

#[test]
fn a_valid_image_is_pinned_and_the_first_stays_the_thumbnail() {
    let fixture = Fixture::new();
    fixture.pin(URL, PNG, false).expect("first image");
    let gif = b"GIF89a-second-image";
    fixture
        .pin("https://example.com/second.gif", gif, false)
        .expect("second image");

    let manifest: PackageManifest = serde_json::from_str(&fixture.text()).expect("manifest");
    assert_eq!(manifest.media.len(), 2);
    assert_eq!(manifest.media[0].url, URL);
    assert_eq!(manifest.media[0].size, PNG.len() as u64);
    assert_eq!(
        manifest.media[0].blake3,
        blake3::hash(PNG).to_hex().as_str()
    );
    assert_eq!(
        manifest.media[1].blake3,
        blake3::hash(gif).to_hex().as_str()
    );
}

#[test]
fn a_dry_run_leaves_the_manifest_unchanged() {
    let fixture = Fixture::new();
    fixture.pin(URL, PNG, true).expect("dry run");
    assert_eq!(fixture.text(), MANIFEST);
}

#[test]
fn an_oversized_file_and_a_file_that_is_no_image_are_refused() {
    let fixture = Fixture::new();
    let mut large = PNG.to_vec();
    large.resize(MEDIA_FILE_LIMIT as usize + 1, 0);
    for (body, message) in [
        (large.as_slice(), "is larger than"),
        (b"<html></html>".as_slice(), "is not a PNG"),
        (b"".as_slice(), "is not a PNG"),
    ] {
        let error = fixture.pin(URL, body, false).expect_err("refused");
        assert_eq!(code_of(&error), Some(ErrorCode::MediaInvalid));
        assert!(error.to_string().contains(message), "{error:#}");
    }
    assert_eq!(fixture.text(), MANIFEST);
}

#[test]
fn a_duplicate_image_is_refused_under_another_url() {
    let fixture = Fixture::new();
    fixture.pin(URL, PNG, false).expect("first image");
    let before = fixture.text();
    let error = fixture
        .pin("https://example.com/copy.png", PNG, false)
        .expect_err("refused");
    assert!(error.to_string().contains("already pinned"), "{error:#}");
    assert_eq!(fixture.text(), before);
}

#[test]
fn the_release_limit_and_a_plain_http_url_are_refused() {
    let fixture = Fixture::new();
    for index in 0..4_u8 {
        let mut image = PNG.to_vec();
        image.resize(MEDIA_FILE_LIMIT as usize, index);
        let url = format!("https://example.com/{index}.png");
        fixture
            .pin(&url, &image, false)
            .expect("image within limit");
    }
    let before = fixture.text();
    let total = fixture.pin(URL, PNG, false).expect_err("refused");
    assert!(format!("{total:#}").contains("must total"), "{total:#}");
    let http = fixture
        .pin("http://example.com/shot.png", PNG, false)
        .expect_err("refused");
    assert!(http.to_string().contains("must be HTTPS"), "{http:#}");
    assert_eq!(fixture.text(), before);
}
