use super::{MediaCache, MediaType};
use crate::acquisition::{FetchError, SourceBody, SourcePolicy, SourceTransport};
use crate::buckets::{Media, MEDIA_FILE_LIMIT};
use crate::error::{code_of, ErrorCode};
use std::cell::Cell;
use std::fs;
use std::io::Cursor;
use std::time::{Duration, SystemTime};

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

#[test]
fn a_pin_that_leaves_the_cache_is_refused_before_any_io() {
    let cache_root = tempfile::tempdir().expect("cache");
    let media_root = cache_root.path().join("media");
    fs::create_dir_all(&media_root).expect("media folder");
    let outside = cache_root.path().join("outside.png");
    fs::write(&outside, PNG).expect("outside file");
    let cache = MediaCache::new(cache_root.path());
    for pin in [
        "../outside.png".to_owned(),
        "..".repeat(32),
        "A".repeat(64),
        "a".repeat(63),
        "a".repeat(65),
        "g".repeat(64),
        String::new(),
    ] {
        let media = Media::new("https://example.com/x.png".into(), pin, PNG.len() as u64);
        assert_eq!(cache.cached(&media).expect("refused quietly"), None);
        let transport = Fake::serving(PNG);
        assert_eq!(
            failure_code(cache.fetch(&media, &transport, &SourcePolicy::default())),
            ErrorCode::MediaInvalid
        );
        assert_eq!(transport.opened.get(), 0, "a refused pin never downloads");
    }
    assert_eq!(fs::read(&outside).expect("outside file"), PNG);
    assert_eq!(
        fs::read_dir(&media_root).expect("media folder").count(),
        0,
        "a refused pin writes nothing"
    );
}

#[test]
fn an_impossible_declared_size_is_refused_before_the_cache_is_read() {
    let cache_root = tempfile::tempdir().expect("cache");
    let cache = MediaCache::new(cache_root.path());
    let media_root = cache_root.path().join("media");
    fs::create_dir_all(&media_root).expect("media folder");
    let empty_pin = blake3::hash(b"").to_hex().to_string();
    fs::write(media_root.join(&empty_pin), b"").expect("empty cache file");
    let empty = Media::new("https://example.com/empty.png".into(), empty_pin, 0);
    assert_eq!(cache.cached(&empty).expect("refused quietly"), None);
    let oversized = Media::new(
        "https://example.com/huge.png".into(),
        blake3::hash(PNG).to_hex().to_string(),
        MEDIA_FILE_LIMIT + 1,
    );
    assert_eq!(cache.cached(&oversized).expect("refused quietly"), None);
    for media in [&empty, &oversized] {
        let transport = Fake::serving(PNG);
        assert_eq!(
            failure_code(cache.fetch(media, &transport, &SourcePolicy::default())),
            ErrorCode::MediaInvalid
        );
        assert_eq!(transport.opened.get(), 0, "no impossible size downloads");
    }
}

#[test]
fn pruning_removes_the_files_used_longest_ago_first() {
    let cache_root = tempfile::tempdir().expect("cache");
    let cache = MediaCache::new(cache_root.path());
    cache.prune(0).expect("a cache without a folder");
    let images: Vec<Vec<u8>> = (0..4).map(|index| [PNG, &[index]].concat()).collect();
    let policy = SourcePolicy::default();
    for (index, image) in images.iter().enumerate() {
        let cached = cache
            .fetch(&media_for(image), &Fake::serving(image), &policy)
            .expect("fetch");
        let used = SystemTime::now() - Duration::from_secs(1000 - index as u64);
        fs::File::options()
            .write(true)
            .open(cached.path)
            .and_then(|file| file.set_modified(used))
            .expect("an older use");
    }
    cache
        .fetch(&media_for(&images[0]), &Fake::offline(), &policy)
        .expect("a cache hit is a new use");

    let two_files = images[0].len() as u64 * 2;
    cache.prune(two_files).expect("prune");
    let held: Vec<bool> = images
        .iter()
        .map(|image| cache.path(&media_for(image)).exists())
        .collect();
    assert_eq!(held, [true, false, false, true]);
}

#[test]
fn pruning_removes_only_files_that_the_cache_wrote() {
    let cache_root = tempfile::tempdir().expect("cache");
    let cache = MediaCache::new(cache_root.path());
    let image = cache
        .fetch(
            &media_for(PNG),
            &Fake::serving(PNG),
            &SourcePolicy::default(),
        )
        .expect("fetch")
        .path;
    let folder = image.parent().expect("media folder");
    let pin = "a".repeat(64);
    let file = |name: &str, age: u64| {
        let path = folder.join(name);
        fs::write(&path, b"bytes").expect("file");
        fs::File::options()
            .write(true)
            .open(&path)
            .and_then(|file| file.set_modified(SystemTime::now() - Duration::from_secs(age)))
            .expect("age");
        path
    };
    let day = 24 * 60 * 60;
    let kept = [
        file("family-video.mp4", day),
        file("notes.partial", day),
        file(&format!("{pin}.png"), day),
        file(&format!("{pin}new.partial"), 0),
    ];
    let abandoned = file(&format!("{pin}old.partial"), day);

    cache.prune(u64::MAX).expect("prune");
    assert!(!abandoned.exists());
    assert!(image.exists());
    cache.prune(0).expect("prune");
    assert!(!image.exists());
    for path in kept {
        assert!(path.exists(), "{}", path.display());
    }
}
