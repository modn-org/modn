use crate::acquisition::index::{index_path, ArchiveIndex, ArchivePin};
use crate::acquisition::{ArchiveCache, ArchiveDigest, CacheKey, CacheUse};
use std::collections::BTreeSet;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use tempfile::tempdir;

const BYTES: &[u8] = b"verified lookup bytes";

fn pin(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

fn digest(bytes: &[u8]) -> ArchiveDigest {
    ArchiveDigest::new(&pin(bytes)).unwrap()
}

fn key_for<'a>(game: &'a str, url: &'a str, blake3: &'a str) -> CacheKey<'a> {
    CacheKey::new(game, "mod", "1", url, blake3)
}

fn store(cache: &ArchiveCache, key: &CacheKey<'_>, bytes: &[u8]) -> PathBuf {
    cache
        .acquire(key, CacheUse::Refresh, |_| Ok(Cursor::new(bytes.to_vec())))
        .unwrap()
        .path
}

fn first_entry(cache: &ArchiveCache, bytes: &[u8]) -> (String, PathBuf) {
    let archive_pin = pin(bytes);
    let key = CacheKey::new(
        "aaa-game",
        "mod",
        "1",
        "https://aaa.invalid/a.zip",
        &archive_pin,
    );
    let path = store(cache, &key, bytes);
    (archive_pin, path)
}

fn second_entry(cache: &ArchiveCache, bytes: &[u8]) -> PathBuf {
    let pin = pin(bytes);
    let key = CacheKey::new("zzz-game", "mod", "1", "https://zzz.invalid/z.zip", &pin);
    store(cache, &key, bytes)
}

fn name_of(path: &Path) -> String {
    path.file_name().unwrap().to_string_lossy().into_owned()
}

fn file_names(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn cached_by_digest_uses_a_verified_index_hint_then_falls_back_to_scan() {
    let dir = tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    let (_, first) = first_entry(&cache, BYTES);
    let second = second_entry(&cache, BYTES);
    let archive_digest = digest(BYTES);
    let pin = ArchivePin::blake3(archive_digest.as_str()).unwrap();
    assert_eq!(
        ArchiveIndex::read(cache.root())
            .unwrap()
            .file_name(&pin)
            .unwrap(),
        name_of(&second)
    );

    assert_eq!(
        cache.cached_by_digest(&archive_digest).unwrap(),
        Some(second.clone()),
        "the index hint chooses between two verified entries"
    );

    fs::write(&second, b"tampered").unwrap();
    assert_eq!(
        cache.cached_by_digest(&archive_digest).unwrap(),
        Some(first.clone()),
        "a tampered hint falls back to the scan"
    );
    assert_eq!(fs::read(&second).unwrap(), b"tampered");
    assert_eq!(
        ArchiveIndex::read(cache.root())
            .unwrap()
            .file_name(&pin)
            .unwrap(),
        name_of(&second),
        "the lookup does not rewrite the stale hint"
    );

    fs::write(&first, b"also tampered").unwrap();
    assert_eq!(cache.cached_by_digest(&archive_digest).unwrap(), None);
    assert_eq!(fs::read(&first).unwrap(), b"also tampered");
}

#[test]
fn a_direct_tampered_entry_is_refused_without_being_deleted() {
    let dir = tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    let (archive_pin, path) = first_entry(&cache, BYTES);
    let key = key_for("aaa-game", "https://aaa.invalid/a.zip", &archive_pin);
    fs::write(&path, b"tampered").unwrap();
    let archive_digest = digest(BYTES);

    assert_eq!(cache.cached(&key).unwrap(), None);
    assert_eq!(
        cache
            .cached_package_pin(Some(&key), archive_digest.as_str())
            .unwrap(),
        None
    );
    assert_eq!(cache.cached_by_digest(&archive_digest).unwrap(), None);
    assert_eq!(fs::read(&path).unwrap(), b"tampered");
}

#[test]
fn a_non_regular_direct_entry_is_an_error() {
    let dir = tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    let archive_digest = digest(BYTES);
    let key = key_for(
        "aaa-game",
        "https://aaa.invalid/a.zip",
        archive_digest.as_str(),
    );
    fs::create_dir_all(cache.path(&key)).unwrap();

    let error = cache.cached(&key).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("cache entry is not a regular file"),
        "{error}"
    );
    let error = cache
        .cached_package_pin(Some(&key), archive_digest.as_str())
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("cache entry is not a regular file"),
        "{error}"
    );
}

#[test]
fn a_missing_index_is_not_written_by_pin_lookup() {
    let dir = tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    let (_, entry) = first_entry(&cache, BYTES);
    fs::remove_file(index_path(cache.root())).unwrap();
    let before = file_names(cache.root());

    assert_eq!(
        cache.cached_by_pin(&pin(BYTES)).unwrap(),
        Some(entry.clone())
    );
    assert_eq!(cache.cached_by_digest(&digest(BYTES)).unwrap(), Some(entry));
    assert_eq!(file_names(cache.root()), before);
    assert!(!index_path(cache.root()).exists());
}

#[test]
fn a_corrupt_index_is_not_modified_by_lookups() {
    let dir = tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    let (_, entry) = first_entry(&cache, BYTES);
    let corrupt = b"garbage bytes";
    fs::write(index_path(cache.root()), corrupt).unwrap();
    let before = file_names(cache.root());

    assert_eq!(
        cache.cached_by_digest(&digest(BYTES)).unwrap(),
        Some(entry.clone())
    );
    assert_eq!(cache.cached_by_pin(&pin(BYTES)).unwrap(), Some(entry));
    assert_eq!(fs::read(index_path(cache.root())).unwrap(), corrupt);
    assert_eq!(file_names(cache.root()), before);
}

#[test]
fn a_legacy_sha256_index_is_not_modified_by_pin_lookup() {
    let dir = tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    let (_, entry) = first_entry(&cache, BYTES);
    let archive_pin = pin(BYTES);
    let legacy = format!(
        r#"{{"version":1,"entries":{{"sha256:{archive_pin}":"{}"}}}}"#,
        name_of(&entry)
    );
    fs::write(index_path(cache.root()), &legacy).unwrap();
    let before = file_names(cache.root());

    assert_eq!(
        cache
            .cached_by_pin(&format!("blake3:{archive_pin}"))
            .unwrap(),
        Some(entry)
    );
    assert_eq!(
        fs::read_to_string(index_path(cache.root())).unwrap(),
        legacy
    );
    assert_eq!(file_names(cache.root()), before);
}

#[test]
fn cached_by_pin_accepts_raw_and_prefixed_pins_only() {
    let dir = tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    let (_, entry) = first_entry(&cache, BYTES);
    let archive_pin = pin(BYTES);

    assert_eq!(
        cache.cached_by_pin(&archive_pin).unwrap(),
        Some(entry.clone())
    );
    assert_eq!(
        cache
            .cached_by_pin(&format!("blake3:{archive_pin}"))
            .unwrap(),
        Some(entry)
    );
    assert_eq!(cache.cached_by_pin("").unwrap(), None);
    assert_eq!(cache.cached_by_pin("blake3:").unwrap(), None);
    assert_eq!(cache.cached_by_pin("blake3:abc").unwrap(), None);
    assert_eq!(
        cache.cached_by_pin(&archive_pin.to_uppercase()).unwrap(),
        None
    );
    assert_eq!(
        cache
            .cached_by_pin(&format!("sha256:{archive_pin}"))
            .unwrap(),
        None
    );
}

#[test]
fn cached_package_pin_uses_the_key_when_present_and_the_pin_otherwise() {
    let dir = tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    let (archive_pin, entry) = first_entry(&cache, BYTES);
    let key = key_for("aaa-game", "https://aaa.invalid/a.zip", &archive_pin);
    let alias = key_for(
        "other-game",
        "https://other.invalid/alias.zip",
        &archive_pin,
    );

    assert_eq!(
        cache.cached_package_pin(Some(&key), "ignored").unwrap(),
        Some(entry.clone())
    );
    assert_eq!(
        cache
            .cached_package_pin(Some(&alias), &archive_pin)
            .unwrap(),
        Some(entry.clone())
    );
    assert_eq!(
        cache.cached_package_pin(None, &archive_pin).unwrap(),
        Some(entry.clone())
    );
    assert_eq!(
        cache
            .cached_package_pin(None, &format!("blake3:{archive_pin}"))
            .unwrap(),
        Some(entry)
    );
    assert_eq!(cache.cached_package_pin(None, "not-a-pin").unwrap(), None);
}

#[test]
fn cached_prefixed_checks_name_digest_size_and_bytes() {
    let dir = tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    fs::create_dir_all(cache.root()).unwrap();
    let prefix = "game#mod#1#nexus-v2-1-2-blake3-";
    let bytes = b"prefixed genuine bytes";
    let archive_pin = pin(bytes);
    let tampered_pin = pin(b"other bytes");
    let tampered = cache.root().join(format!("{prefix}{tampered_pin}.zip"));
    fs::write(&tampered, b"tampered bytes").unwrap();
    fs::write(
        cache.root().join(format!("{prefix}not-hex.zip")),
        b"ignored name",
    )
    .unwrap();

    assert_eq!(
        cache.cached_prefixed(prefix, ".zip", None).unwrap(),
        None,
        "a mismatched digest is skipped"
    );
    assert_eq!(fs::read(&tampered).unwrap(), b"tampered bytes");

    let genuine = cache.root().join(format!("{prefix}{archive_pin}.zip"));
    fs::write(&genuine, bytes).unwrap();
    assert_eq!(
        cache.cached_prefixed(prefix, ".zip", None).unwrap(),
        Some((genuine.clone(), archive_pin.clone()))
    );
    assert_eq!(
        cache
            .cached_prefixed(prefix, ".zip", Some(bytes.len() as u64 - 1))
            .unwrap(),
        None,
        "an entry over the byte bound is skipped"
    );
    assert_eq!(
        cache
            .cached_prefixed(prefix, ".zip", Some(bytes.len() as u64))
            .unwrap(),
        Some((genuine.clone(), archive_pin))
    );
    assert_eq!(cache.cached_prefixed(prefix, ".7z", None).unwrap(), None);
    assert_eq!(fs::read(&genuine).unwrap(), bytes);
}

#[test]
fn scan_lookups_skip_retired_and_non_file_entries() {
    let dir = tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    fs::create_dir_all(cache.root()).unwrap();
    let bytes = b"retired bytes";
    let archive_pin = pin(bytes);
    let retired = cache.root().join(format!(
        "game#mod#1#git-{}-{archive_pin}.zip",
        "a".repeat(40)
    ));
    fs::write(&retired, bytes).unwrap();
    let directory_name = cache
        .root()
        .join(format!("game#mod#1#nexus-v2-1-2-blake3-{archive_pin}.zip"));
    fs::create_dir_all(&directory_name).unwrap();

    assert_eq!(cache.cached_by_pin(&archive_pin).unwrap(), None);
    assert_eq!(
        cache
            .cached_prefixed("game#mod#1#nexus-v2-1-2-blake3-", ".zip", None)
            .unwrap(),
        None
    );
    assert_eq!(fs::read(&retired).unwrap(), bytes);
}

#[test]
fn listed_names_the_digests_that_have_an_entry() {
    let directory = tempdir().unwrap();
    let cache = ArchiveCache::new(directory.path().join("cache"));
    let wanted = |bytes: &[&[u8]]| {
        bytes
            .iter()
            .map(|bytes| pin(bytes))
            .collect::<BTreeSet<_>>()
    };
    assert_eq!(cache.listed(&wanted(&[BYTES])).unwrap(), wanted(&[]));

    let (_, indexed) = first_entry(&cache, BYTES);
    let unindexed: &[u8] = b"an entry that the index does not name";
    fs::write(cache.root().join("aaa-game#other#1#0000000.zip"), unindexed).unwrap();
    let all = wanted(&[BYTES, unindexed, b"absent"]);
    assert_eq!(cache.listed(&all).unwrap(), wanted(&[BYTES, unindexed]));
    for one in [BYTES, unindexed] {
        assert_eq!(cache.listed(&wanted(&[one])).unwrap(), wanted(&[one]));
    }

    fs::remove_file(indexed).unwrap();
    assert_eq!(cache.listed(&all).unwrap(), wanted(&[unindexed]));
}
