use super::{open_regular, LocalLabel, Reported};
use crate::acquisition::index::{ArchiveIndex, ArchivePin};
use crate::acquisition::{ArchiveCache, ArchiveDigest};
use crate::error::{code_of, ErrorCode};
use crate::progress::{CancellationToken, OperationControl, ProgressEvent};
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tempfile::{tempdir, TempDir};

const BYTES: &[u8] = b"local archive bytes";
const LABEL: LocalLabel<'static> = LocalLabel {
    game_id: "test-game",
    mod_id: "My Mod",
    version: None,
    package: None,
};

struct World {
    _dir: TempDir,
    archive: PathBuf,
    cache: ArchiveCache,
}

fn world() -> World {
    let dir = tempdir().expect("fixture");
    let archive = dir.path().join("My Mod.zip");
    fs::write(&archive, BYTES).expect("archive");
    let cache = ArchiveCache::new(dir.path().join("cache"));
    World {
        _dir: dir,
        archive,
        cache,
    }
}

fn pin(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

fn keep(world: &World, archive: &Path) -> anyhow::Result<()> {
    world
        .cache
        .keep_local(archive, &pin(BYTES), &LABEL, &OperationControl::default())
}

fn files(cache: &ArchiveCache) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(cache.root())
        .map(|entries| {
            entries
                .map(|entry| entry.expect("entry").file_name().to_string_lossy().into())
                .filter(|name: &String| name != ".digest-index.json")
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

fn entry(extension: &str) -> String {
    format!(
        "test-game#My_Mod#unknown#local-v1-blake3-{}{extension}",
        pin(BYTES)
    )
}

#[test]
fn a_kept_archive_is_found_by_its_name() {
    let world = world();
    keep(&world, &world.archive).expect("keep");
    assert_eq!(files(&world.cache), [entry(".zip")]);

    let digest = ArchiveDigest::new(&pin(BYTES)).expect("digest");
    let found = world.cache.known_entry(&digest).expect("lookup");
    assert_eq!(found, Some(world.cache.root().join(entry(".zip"))));
    let entries = world.cache.entries(Some("My Mod")).expect("entries");
    assert_eq!(entries.len(), 1);
    assert!(entries[0].local);
    assert!(!entries[0].retired);
}

#[test]
fn an_archive_in_the_cache_gets_no_second_copy() {
    let world = world();
    fs::create_dir_all(world.cache.root()).expect("cache");
    let cached = world.cache.root().join("test-game#mod#1.0#0000000.zip");
    fs::write(&cached, BYTES).expect("cached");
    keep(&world, &cached).expect("the cached file itself");
    assert_eq!(files(&world.cache), ["test-game#mod#1.0#0000000.zip"]);

    keep(&world, &world.archive).expect("keep");
    keep(&world, &world.archive).expect("keep again");
    assert_eq!(files(&world.cache).len(), 2);
}

#[test]
fn a_damaged_copy_is_written_again() {
    let world = world();
    keep(&world, &world.archive).expect("keep");
    let copy = world.cache.root().join(entry(".zip"));
    fs::write(&copy, b"damaged").expect("damage");
    assert_eq!(
        world.cache.cached_by_pin(&pin(BYTES)).expect("lookup"),
        None
    );

    keep(&world, &world.archive).expect("keep again");
    assert_eq!(fs::read(&copy).expect("copy"), BYTES);
}

#[test]
fn a_file_with_a_foreign_name_in_the_cache_folder_gets_a_copy() {
    let world = world();
    fs::create_dir_all(world.cache.root()).expect("cache");
    let stray = world.cache.root().join("stray.7z");
    fs::write(&stray, BYTES).expect("stray");
    keep(&world, &stray).expect("keep");
    assert!(files(&world.cache).contains(&entry(".7z")));
}

#[test]
fn a_long_name_stays_short_enough_for_windows() {
    let world = world();
    let long = "x".repeat(300);
    let label = LocalLabel {
        game_id: &long,
        mod_id: &long,
        version: Some(&long),
        package: None,
    };
    world
        .cache
        .keep_local(
            &world.archive,
            &pin(BYTES),
            &label,
            &OperationControl::default(),
        )
        .expect("keep");
    let names = files(&world.cache);
    assert_eq!(names.len(), 1);
    assert!(names[0].len() < 210, "{}", names[0].len());
    let found = world.cache.entries(Some(&long)).expect("entries");
    assert_eq!(found.len(), 1);
    assert!(found[0].local);
}

#[test]
fn a_copy_keeps_the_extension_of_any_file_name() {
    for (name, extension) in [
        ("Mod #2.zip", ".zip"),
        ("v1.2 #3.ZIP", ".ZIP"),
        ("a#b.7z", ".7z"),
    ] {
        let world = world();
        let archive = world.archive.with_file_name(name);
        fs::write(&archive, BYTES).expect("archive");
        keep(&world, &archive).expect("keep");
        assert_eq!(files(&world.cache), [entry(extension)], "{name}");
    }
}

#[test]
fn a_download_with_the_same_bytes_does_not_replace_the_copy() {
    let world = world();
    fs::create_dir_all(world.cache.root()).expect("cache");
    let download = format!("test-game#mod#1.0#nexus-v2-1-2-blake3-{}.zip", pin(BYTES));
    fs::write(world.cache.root().join(&download), BYTES).expect("download");
    keep(&world, &world.archive).expect("keep");
    keep(&world, &world.archive).expect("keep again");
    assert_eq!(files(&world.cache), [entry(".zip"), download]);
}

#[test]
fn a_copy_leaves_the_digest_of_a_download_in_the_index() {
    let world = world();
    fs::create_dir_all(world.cache.root()).expect("cache");
    let download = "test-game#mod#1.0#0000000.zip";
    fs::write(world.cache.root().join(download), BYTES).expect("download");
    let digest = pin(BYTES);
    let index_pin = ArchivePin::blake3(&digest).expect("pin");
    ArchiveIndex::record(world.cache.root(), index_pin, download.to_owned());

    keep(&world, &world.archive).expect("keep");
    assert_eq!(files(&world.cache).len(), 2);
    let index = ArchiveIndex::read(world.cache.root()).expect("index");
    assert_eq!(index.digest_of(download), Some(digest.as_str()));
}

#[test]
fn a_copy_that_another_process_removed_is_no_copy() {
    let world = world();
    let gone = world.archive.with_file_name("gone.zip");
    assert!(open_regular(&gone).expect("a removed file").is_none());
    let folder = world.archive.parent().expect("folder");
    assert!(open_regular(folder).expect("a folder").is_none());
    assert!(open_regular(&world.archive).expect("a file").is_some());
}

#[test]
fn the_check_of_a_copy_can_be_cancelled() {
    let world = world();
    keep(&world, &world.archive).expect("keep");
    let token = CancellationToken::new();
    token.cancel();
    let control = OperationControl::new(token, |_| {});
    let digest = ArchiveDigest::new(&pin(BYTES)).expect("digest");
    let error = world
        .cache
        .has_local(&digest, &LABEL, &control)
        .expect_err("cancelled");
    assert_eq!(code_of(&error), Some(ErrorCode::Cancelled));
}

#[test]
fn a_slow_copy_reports_that_it_still_runs() {
    let events = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&events);
    let control = OperationControl::new(CancellationToken::new(), move |event| {
        seen.lock().expect("events").push(event.clone());
    });
    let mut reader = Reported {
        inner: BYTES,
        control: &control,
        package: Some("main/test-game/mod"),
        interval: Duration::ZERO,
        last: Instant::now(),
    };
    io::copy(&mut reader, &mut io::sink()).expect("copy");
    let events = events.lock().expect("events");
    let expected = ProgressEvent::Extract {
        package: Some("main/test-game/mod".to_owned()),
    };
    assert!(!events.is_empty());
    assert!(events.iter().all(|event| *event == expected));
}

struct FullDisk(u8);

impl Read for FullDisk {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.0 == 0 {
            return Err(io::ErrorKind::StorageFull.into());
        }
        self.0 -= 1;
        buffer.fill(1);
        Ok(buffer.len())
    }
}

#[test]
fn a_full_disk_leaves_no_part_of_the_copy() {
    let world = world();
    let digest = ArchiveDigest::new(&pin(BYTES)).expect("digest");
    let error = world
        .cache
        .store_local(
            FullDisk(2),
            &world.archive,
            &digest,
            &LABEL,
            &OperationControl::default(),
        )
        .expect_err("full disk");
    assert_eq!(code_of(&error), Some(ErrorCode::IoError));
    assert!(files(&world.cache).is_empty());
}

#[test]
fn a_changed_or_cancelled_copy_is_not_kept() {
    let world = world();
    fs::write(&world.archive, b"changed").expect("change");
    let error = keep(&world, &world.archive).expect_err("changed");
    assert_eq!(code_of(&error), Some(ErrorCode::DigestMismatch));

    fs::write(&world.archive, BYTES).expect("original");
    let token = CancellationToken::new();
    token.cancel();
    let control = OperationControl::new(token, |_| {});
    let error = world
        .cache
        .keep_local(&world.archive, &pin(BYTES), &LABEL, &control)
        .expect_err("cancelled");
    assert_eq!(code_of(&error), Some(ErrorCode::Cancelled));
    assert!(files(&world.cache).is_empty());
}

#[test]
fn only_a_needed_copy_of_the_named_mod_is_listed() {
    let world = world();
    keep(&world, &world.archive).expect("keep");
    let used = BTreeSet::from([pin(BYTES)]);
    let listed = |mod_id, used: &BTreeSet<String>| {
        let entries = world.cache.entries(mod_id).expect("entries");
        entries
            .iter()
            .filter(|entry| entry.is_needed_copy(used))
            .count()
    };
    assert_eq!(listed(None, &used), 1);
    assert_eq!(listed(Some("My Mod"), &used), 1);
    assert_eq!(listed(Some("other"), &used), 0);
    assert_eq!(listed(None, &BTreeSet::new()), 0);
}
