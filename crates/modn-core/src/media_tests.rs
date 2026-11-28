use super::{MediaCache, MediaType};
use crate::acquisition::{FetchError, SourceBody, SourcePolicy, SourceTransport};
use crate::buckets::{Media, MEDIA_FILE_LIMIT};
use crate::error::{code_of, ErrorCode};
use std::cell::Cell;
use std::fs;
use std::io::Cursor;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n-fixture-image-bytes";

struct Fake {
    body: Option<Vec<u8>>,
    opened: Cell<u32>,
}

impl Fake {
    fn serving(body: &[u8]) -> Self {
        Self {
            body: Some(body.to_vec()),
            opened: Cell::new(0),
        }
    }

    fn offline() -> Self {
        Self {
            body: None,
            opened: Cell::new(0),
        }
    }
}

impl SourceTransport for Fake {
    fn open(&self, _url: &str, _policy: &SourcePolicy) -> Result<SourceBody, FetchError> {
        self.opened.set(self.opened.get() + 1);
        let body = self.body.clone().ok_or(FetchError::Http(404))?;
        Ok(SourceBody::new(Box::new(Cursor::new(body)), None))
    }
}

fn media_for(bytes: &[u8]) -> Media {
    Media::new(
        "https://example.com/shot.png".into(),
        blake3::hash(bytes).to_hex().to_string(),
        bytes.len() as u64,
    )
}

fn failure_code(result: anyhow::Result<super::CachedMedia>) -> ErrorCode {
    code_of(&result.expect_err("refused")).expect("a coded error")
}

#[test]
fn a_verified_download_is_cached_and_reused() {
    let cache_root = tempfile::tempdir().expect("cache");
    let cache = MediaCache::new(cache_root.path());
    let media = media_for(PNG);
    let transport = Fake::serving(PNG);

    let fetched = cache
        .fetch(&media, &transport, &SourcePolicy::default())
        .expect("fetch");
    assert_eq!(fetched.media_type, MediaType::Png);
    assert_eq!(fs::read(&fetched.path).expect("cached bytes"), PNG);
    assert_eq!(
        fetched.path,
        cache_root.path().join("media").join(&media.blake3)
    );

    let again = cache
        .fetch(&media, &Fake::offline(), &SourcePolicy::default())
        .expect("cache hit");
    assert_eq!(again, fetched);
    assert_eq!(transport.opened.get(), 1);
}

#[test]
fn a_pin_mismatch_leaves_nothing_in_the_cache() {
    let cache_root = tempfile::tempdir().expect("cache");
    let cache = MediaCache::new(cache_root.path());
    let mut other = PNG.to_vec();
    other[12] ^= 1;
    let code = failure_code(cache.fetch(
        &media_for(PNG),
        &Fake::serving(&other),
        &SourcePolicy::default(),
    ));
    assert_eq!(code, ErrorCode::DigestMismatch);
    let media = cache_root.path().join("media");
    assert_eq!(fs::read_dir(media).expect("media folder").count(), 0);
}

#[test]
fn a_body_of_the_wrong_size_is_refused() {
    let cache_root = tempfile::tempdir().expect("cache");
    let cache = MediaCache::new(cache_root.path());
    let mut longer = PNG.to_vec();
    longer.push(0);
    for body in [longer.as_slice(), &PNG[..PNG.len() - 1]] {
        let code = failure_code(cache.fetch(
            &media_for(PNG),
            &Fake::serving(body),
            &SourcePolicy::default(),
        ));
        assert_eq!(code, ErrorCode::MediaInvalid);
    }
    let oversized = Media::new(
        "https://example.com/huge.png".into(),
        "a".repeat(64),
        MEDIA_FILE_LIMIT + 1,
    );
    let transport = Fake::serving(PNG);
    let code = failure_code(cache.fetch(&oversized, &transport, &SourcePolicy::default()));
    assert_eq!(code, ErrorCode::MediaInvalid);
    assert_eq!(
        transport.opened.get(),
        0,
        "an oversized file is never requested"
    );
}

#[test]
fn a_file_that_is_not_an_image_is_refused() {
    let cache_root = tempfile::tempdir().expect("cache");
    let cache = MediaCache::new(cache_root.path());
    let script = b"<script>alert(1)</script>";
    let code = failure_code(cache.fetch(
        &media_for(script),
        &Fake::serving(script),
        &SourcePolicy::default(),
    ));
    assert_eq!(code, ErrorCode::MediaInvalid);
}

#[test]
fn a_source_failure_is_a_download_failure() {
    let cache_root = tempfile::tempdir().expect("cache");
    let cache = MediaCache::new(cache_root.path());
    let code =
        failure_code(cache.fetch(&media_for(PNG), &Fake::offline(), &SourcePolicy::default()));
    assert_eq!(code, ErrorCode::DownloadFailed);
}

#[test]
fn a_changed_cache_file_is_not_trusted() {
    let cache_root = tempfile::tempdir().expect("cache");
    let cache = MediaCache::new(cache_root.path());
    let media = media_for(PNG);
    fs::create_dir_all(cache_root.path().join("media")).expect("media folder");
    let mut changed = PNG.to_vec();
    changed[12] ^= 1;
    fs::write(cache.path(&media), changed).expect("changed file");
    assert_eq!(cache.cached(&media).expect("read"), None);
    let fetched = cache
        .fetch(&media, &Fake::serving(PNG), &SourcePolicy::default())
        .expect("refetch");
    assert_eq!(fs::read(fetched.path).expect("bytes"), PNG);
}
