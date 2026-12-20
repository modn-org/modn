use super::{CommitError, CommitSpec, Committed, Destination, DigestRule, IndexUpdate};
use crate::acquisition::index::index_path;
use crate::acquisition::ArchiveCache;
use crate::acquisition::ArchiveDigest;
use std::fs;
use std::io::{self, Cursor, Read};
use tempfile::tempdir;

fn digest(bytes: &[u8]) -> ArchiveDigest {
    ArchiveDigest::new(&blake3::hash(bytes).to_hex()).unwrap()
}

fn named(name: &str, limit: u64) -> CommitSpec<'static> {
    CommitSpec {
        destination: Destination::Named(name.to_owned()),
        limit,
        digest: DigestRule::Computed,
        index: IndexUpdate::None,
        temp_prefix: format!("{name}."),
    }
}

fn directory_names(cache: &ArchiveCache) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(cache.root())
        .map(|entries| {
            entries
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

#[test]
fn expected_digest_commit_writes_and_records_the_pin() {
    let dir = tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    fs::create_dir_all(cache.root()).unwrap();
    let bytes = b"verified archive bytes";
    let pin = digest(bytes);
    let spec = CommitSpec {
        digest: DigestRule::Expected(&pin),
        index: IndexUpdate::RecordPin,
        ..named("entry#mod#1#0000000.zip", 1024)
    };

    let committed: Committed = cache
        .commit_stream(spec, Cursor::new(bytes.as_slice()))
        .unwrap();

    assert_eq!(committed.path, cache.root().join("entry#mod#1#0000000.zip"));
    assert_eq!(committed.blake3, pin.as_str());
    assert_eq!(fs::read(&committed.path).unwrap(), bytes);
    let index = fs::read_to_string(index_path(cache.root())).unwrap();
    assert!(
        index.contains(&format!(
            "\"blake3:{}\":\"entry#mod#1#0000000.zip\"",
            pin.as_str()
        )),
        "{index}"
    );
    assert!(directory_names(&cache)
        .iter()
        .all(|name| !name.ends_with(".download")));
}

#[test]
fn computed_digest_commit_names_a_prefixed_entry_and_records_the_pin() {
    let dir = tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    fs::create_dir_all(cache.root()).unwrap();
    let bytes = b"uncataloged archive bytes";
    let pin = digest(bytes);
    let spec = CommitSpec {
        destination: Destination::Prefixed {
            prefix: "game#mod#1#nexus-v2-1-2-blake3-".to_owned(),
            extension: ".7z".to_owned(),
        },
        limit: 1024,
        digest: DigestRule::Computed,
        index: IndexUpdate::RecordPin,
        temp_prefix: "game#mod#1#nexus-v2-1-2-blake3-".to_owned(),
    };

    let committed = cache
        .commit_stream(spec, Cursor::new(bytes.as_slice()))
        .unwrap();

    let expected_name = format!("game#mod#1#nexus-v2-1-2-blake3-{}.7z", pin.as_str());
    assert_eq!(committed.path, cache.root().join(&expected_name));
    assert_eq!(committed.blake3, pin.as_str());
    assert_eq!(fs::read(&committed.path).unwrap(), bytes);
    let index = fs::read_to_string(index_path(cache.root())).unwrap();
    assert!(
        index.contains(&format!("\"blake3:{}\":\"{expected_name}\"", pin.as_str())),
        "{index}"
    );
}

#[test]
fn oversized_commit_leaves_no_entry_partial_or_index() {
    let dir = tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    fs::create_dir_all(cache.root()).unwrap();
    let pin = digest(b"123456789");
    let spec = CommitSpec {
        digest: DigestRule::Expected(&pin),
        index: IndexUpdate::RecordPin,
        ..named("entry#mod#1#0000000.zip", 8)
    };

    let error = cache
        .commit_stream(spec, Cursor::new(&b"123456789"[..]))
        .unwrap_err();

    assert!(matches!(error, CommitError::TooLarge { limit: 8 }));
    assert_eq!(directory_names(&cache), Vec::<String>::new());
    assert!(!index_path(cache.root()).exists());
}

#[test]
fn digest_mismatch_leaves_no_entry_partial_or_index() {
    let dir = tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    fs::create_dir_all(cache.root()).unwrap();
    let expected = digest(b"pinned bytes");
    let actual = digest(b"other bytes");
    let spec = CommitSpec {
        digest: DigestRule::Expected(&expected),
        index: IndexUpdate::RecordPin,
        ..named("entry#mod#1#0000000.zip", 1024)
    };

    let error = cache
        .commit_stream(spec, Cursor::new(&b"other bytes"[..]))
        .unwrap_err();

    match error {
        CommitError::DigestMismatch {
            expected: found_expected,
            actual: found_actual,
        } => {
            assert_eq!(found_expected, expected.as_str());
            assert_eq!(found_actual, actual.as_str());
        }
        other => panic!("unexpected error: {other:?}"),
    }
    assert_eq!(directory_names(&cache), Vec::<String>::new());
    assert!(!index_path(cache.root()).exists());
}

#[test]
fn commit_replaces_a_tampered_target_and_updates_the_index() {
    let dir = tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    fs::create_dir_all(cache.root()).unwrap();
    let bytes = b"genuine bytes";
    let pin = digest(bytes);
    let name = "entry#mod#1#0000000.zip";
    let path = cache.root().join(name);
    fs::write(&path, b"tampered").unwrap();
    let spec = CommitSpec {
        digest: DigestRule::Expected(&pin),
        index: IndexUpdate::RecordPin,
        ..named(name, 1024)
    };

    let committed = cache
        .commit_stream(spec, Cursor::new(bytes.as_slice()))
        .unwrap();

    assert_eq!(committed.path, path);
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let index = fs::read_to_string(index_path(cache.root())).unwrap();
    assert!(
        index.contains(&format!("\"blake3:{}\":\"{name}\"", pin.as_str())),
        "{index}"
    );
    assert!(directory_names(&cache)
        .iter()
        .all(|entry| !entry.ends_with(".download")));
}

#[test]
fn index_update_none_commits_without_creating_an_index() {
    let dir = tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    fs::create_dir_all(cache.root()).unwrap();
    let bytes = b"git archive bytes";
    let pin = digest(bytes);
    let name = "entry#mod#1#git-v2-commit-blake3";
    let spec = CommitSpec {
        digest: DigestRule::Expected(&pin),
        ..named(name, 1024)
    };

    let committed = cache
        .commit_stream(spec, Cursor::new(bytes.as_slice()))
        .unwrap();

    assert_eq!(committed.path, cache.root().join(name));
    assert_eq!(fs::read(&committed.path).unwrap(), bytes);
    assert!(!index_path(cache.root()).exists());
}

#[test]
fn a_copy_error_leaves_no_partial_file() {
    struct Failing {
        sent: bool,
    }

    impl Read for Failing {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if self.sent {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "stopped"));
            }
            self.sent = true;
            buffer[..3].copy_from_slice(b"abc");
            Ok(3)
        }
    }

    let dir = tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    fs::create_dir_all(cache.root()).unwrap();
    let spec = CommitSpec {
        index: IndexUpdate::RecordPin,
        ..named("entry#mod#1#0000000.zip", 1024)
    };

    let error = cache
        .commit_stream(spec, Failing { sent: false })
        .unwrap_err();

    assert!(matches!(error, CommitError::Copy(_)));
    assert_eq!(directory_names(&cache), Vec::<String>::new());
    assert!(!index_path(cache.root()).exists());
}
