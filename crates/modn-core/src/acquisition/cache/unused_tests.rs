use super::{ArchiveCache, RECENT};
use std::cell::Cell;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

fn write_old(root: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = root.join(name);
    fs::write(&path, bytes).expect("archive");
    let file = fs::File::options()
        .write(true)
        .open(&path)
        .expect("open archive");
    file.set_modified(SystemTime::now() - RECENT * 2)
        .expect("age archive");
    path
}

fn digests(bytes: &[&[u8]]) -> BTreeSet<String> {
    bytes
        .iter()
        .map(|bytes| blake3::hash(bytes).to_hex().to_string())
        .collect()
}

#[test]
fn remove_unused_keeps_active_digests_and_removes_unreferenced_and_retired() {
    let dir = tempfile::tempdir().expect("tempdir");
    let cache = ArchiveCache::new(dir.path().to_path_buf());
    let used = write_old(dir.path(), "balatro#used#1.0.0#aaaaaaa.zip", b"used");
    let unused = write_old(dir.path(), "balatro#unused#1.0.0#bbbbbbb.zip", b"unused");
    let retired = write_old(
        dir.path(),
        &format!(
            "balatro#old#1.0.0#git-{}-{}.zip",
            "a".repeat(40),
            "b".repeat(64)
        ),
        b"used",
    );
    let active = digests(&[b"used"]);

    let listed = cache.unused_entries(&active).expect("unused entries");
    assert_eq!(listed.len(), 2);
    assert!(listed.iter().any(|entry| entry.mod_id == "unused"));
    assert!(listed.iter().any(|entry| entry.retired));

    let removed = cache
        .remove_unused(|| Ok(active.clone()))
        .expect("remove unused");
    assert_eq!(removed.len(), 2);
    assert!(used.is_file(), "active archive must remain cached");
    assert!(!unused.exists());
    assert!(!retired.exists());
}

#[test]
fn an_archive_that_an_install_records_during_the_removal_stays() {
    let dir = tempfile::tempdir().expect("tempdir");
    let cache = ArchiveCache::new(dir.path().to_path_buf());
    let archive = write_old(dir.path(), "balatro#new#1.0.0#aaaaaaa.zip", b"new");
    let reads = Cell::new(0);

    let removed = cache
        .remove_unused(|| {
            reads.set(reads.get() + 1);
            Ok(if reads.get() == 1 {
                BTreeSet::new()
            } else {
                digests(&[b"new"])
            })
        })
        .expect("remove unused");

    assert!(removed.is_empty());
    assert!(archive.is_file());
}

#[test]
fn an_archive_of_the_last_hour_is_not_unused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let cache = ArchiveCache::new(dir.path().to_path_buf());
    fs::write(dir.path().join("balatro#new#1.0.0#aaaaaaa.zip"), b"new").expect("archive");

    let unused = cache
        .unused_entries(&BTreeSet::new())
        .expect("unused entries");

    assert!(unused.is_empty());
}

#[test]
fn an_archive_with_its_digest_in_its_name_is_not_read() {
    let dir = tempfile::tempdir().expect("tempdir");
    let cache = ArchiveCache::new(dir.path().to_path_buf());
    let digest = "c".repeat(64);
    write_old(
        dir.path(),
        &format!(
            "balatro#named#1.0.0#git-v2-{}-blake3-{digest}.zip",
            "a".repeat(40)
        ),
        b"other bytes",
    );

    let unused = cache
        .unused_entries(&BTreeSet::from([digest]))
        .expect("unused entries");

    assert!(unused.is_empty());
}
