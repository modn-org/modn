use super::*;
use crate::buckets::PackageManifest;
use crate::error::code_of;
use serde_json::json;

const DAY_SECS: Duration = Duration::from_secs(DAY);

struct Fixture {
    _temp: tempfile::TempDir,
    profile: PathBuf,
    store: SeedStore,
    archive: PathBuf,
}

fn fixture(bytes: &[u8]) -> Fixture {
    let temp = tempfile::tempdir().expect("fixture");
    let roots = ManagerRoots::new(temp.path(), None);
    let archive = temp.path().join("mod.zip");
    fs::write(&archive, bytes).expect("archive");
    Fixture {
        store: SeedStore::new(&roots),
        profile: temp.path().to_owned(),
        archive,
        _temp: temp,
    }
}

fn release(id: &str, bytes: &[u8], redistributable: bool) -> BucketPackage {
    let package: PackageManifest = serde_json::from_value(json!({
        "schema_version": 2,
        "id": id,
        "game": "test-game",
        "name": "Example",
        "version": "1.0",
        "archive_format": "zip",
        "blake3": blake3::hash(bytes).to_hex().to_string(),
        "redistributable": redistributable,
        "sources": [{"kind": "https", "url": format!("https://fixture.invalid/{id}.zip")}],
    }))
    .expect("manifest");
    BucketPackage {
        bucket: "main".to_owned(),
        package,
    }
}

fn enabled(store: &SeedStore, quota: Option<u64>, retain_days: Option<u32>) {
    store
        .save_config(&SeedConfig {
            enabled: true,
            disclosure_accepted: true,
            quota,
            retain_days,
            ..SeedConfig::default()
        })
        .expect("config");
}

#[test]
fn seeding_is_off_by_default() {
    let fixture = fixture(b"archive");

    let config = fixture.store.config().expect("config");

    assert!(!config.enabled);
    assert!(!config.disclosure_accepted);
    assert_eq!(config.max_upload_rate, None);
    assert_eq!(config.quota, None);
    assert_eq!(config.retain_days, Some(30));
    assert!(fixture.store.list().expect("list").is_empty());
}

#[test]
fn an_older_config_takes_disclosure_acceptance_from_enabled() {
    let fixture = fixture(b"archive");
    let folder = fixture.profile.join("seed");
    fs::create_dir_all(&folder).expect("seed folder");
    fs::write(
        folder.join("config.json"),
        br#"{"enabled": true, "retain_days": 30}"#,
    )
    .expect("config");

    let config = fixture.store.config().expect("config");

    assert!(config.enabled);
    assert!(config.disclosure_accepted);
    assert_eq!(config.retain_days, Some(30));
}

#[test]
fn an_archive_without_redistribution_is_refused() {
    let fixture = fixture(b"archive");
    enabled(&fixture.store, None, Some(30));

    let error = fixture
        .store
        .add(
            &release("private", b"archive", false),
            &fixture.archive,
            SystemTime::now(),
        )
        .expect_err("refused");

    assert_eq!(code_of(&error), Some(ErrorCode::NotRedistributable));
    assert!(fixture.store.list().expect("list").is_empty());
}

#[test]
fn a_seeded_copy_survives_the_source_file_and_stop_removes_it() {
    let fixture = fixture(b"archive");
    enabled(&fixture.store, None, Some(30));
    let release = release("shared", b"archive", true);

    let entry = fixture
        .store
        .add(&release, &fixture.archive, SystemTime::now())
        .expect("seed");
    fs::remove_file(&fixture.archive).expect("uninstall removes the original");

    let copy = fixture.store.archive_path(&entry.blake3);
    assert_eq!(fs::read(&copy).expect("seeded copy"), b"archive");
    assert_eq!(entry.size, 7);
    let removed = fixture.store.stop("shared").expect("stop");
    assert_eq!(removed, vec![entry]);
    assert!(!copy.exists());
    assert!(fixture.store.list().expect("list").is_empty());
}

#[test]
fn the_quota_refuses_an_archive_that_does_not_fit() {
    let fixture = fixture(b"archive");
    enabled(&fixture.store, Some(10), Some(30));
    fixture
        .store
        .add(
            &release("first", b"archive", true),
            &fixture.archive,
            SystemTime::now(),
        )
        .expect("fits");
    fs::write(&fixture.archive, b"another").expect("second archive");

    let error = fixture
        .store
        .add(
            &release("second", b"another", true),
            &fixture.archive,
            SystemTime::now(),
        )
        .expect_err("over quota");

    assert_eq!(code_of(&error), Some(ErrorCode::SeedQuotaExceeded));
    assert_eq!(fixture.store.list().expect("list").len(), 1);
}

#[test]
fn retention_counts_from_the_last_upload() {
    let fixture = fixture(b"archive");
    enabled(&fixture.store, None, Some(2));
    let start = SystemTime::now();
    let entry = fixture
        .store
        .add(
            &release("shared", b"archive", true),
            &fixture.archive,
            start,
        )
        .expect("seed");
    fixture
        .store
        .record_upload(&entry.blake3, start + DAY_SECS * 2)
        .expect("upload");

    assert!(fixture
        .store
        .prune(start + DAY_SECS * 3)
        .expect("prune")
        .is_empty());
    let removed = fixture.store.prune(start + DAY_SECS * 5).expect("prune");

    assert_eq!(removed.len(), 1);
    assert_eq!(removed[0].last_upload, Some(unix(start + DAY_SECS * 2)));
    assert!(!fixture.store.archive_path(&entry.blake3).exists());
}

#[test]
fn no_retention_keeps_a_seeded_copy() {
    let fixture = fixture(b"archive");
    enabled(&fixture.store, None, None);
    let start = SystemTime::now();
    let entry = fixture
        .store
        .add(
            &release("shared", b"archive", true),
            &fixture.archive,
            start,
        )
        .expect("seed");

    let removed = fixture.store.prune(start + DAY_SECS * 3650).expect("prune");

    assert!(removed.is_empty());
    assert_eq!(fixture.store.list().expect("list"), vec![entry]);
}

#[test]
fn a_failed_list_save_removes_the_new_copy() {
    let fixture = fixture(b"archive");
    enabled(&fixture.store, None, Some(30));
    fixture.store.fail_saves();

    let error = fixture
        .store
        .add(
            &release("shared", b"archive", true),
            &fixture.archive,
            SystemTime::now(),
        )
        .expect_err("the list cannot be saved");

    assert!(format!("{error:#}").contains("injected"), "{error:#}");
    let pin = blake3::hash(b"archive").to_hex().to_string();
    assert!(!fixture.store.archive_path(&pin).exists());
    assert!(fixture.store.list().expect("list").is_empty());
}

#[test]
fn a_failed_copy_removal_keeps_the_entry_for_a_retry() {
    let fixture = fixture(b"archive");
    enabled(&fixture.store, None, Some(30));
    let entry = fixture
        .store
        .add(
            &release("shared", b"archive", true),
            &fixture.archive,
            SystemTime::now(),
        )
        .expect("seed");
    let copy = fixture.store.archive_path(&entry.blake3);
    fs::remove_file(&copy).expect("remove the copy");
    fs::create_dir(&copy).expect("block the copy path");

    let error = fixture
        .store
        .stop("shared")
        .expect_err("the copy cannot be removed");

    assert!(format!("{error:#}").contains("remove"), "{error:#}");
    assert_eq!(fixture.store.list().expect("list"), vec![entry.clone()]);

    fs::remove_dir(&copy).expect("clear the block");
    assert_eq!(fixture.store.stop("shared").expect("retry"), vec![entry]);
    assert!(fixture.store.list().expect("list").is_empty());
}

#[test]
fn a_copy_that_does_not_match_the_pin_is_refused() {
    let fixture = fixture(b"changed");
    enabled(&fixture.store, None, Some(30));

    let error = fixture
        .store
        .add(
            &release("shared", b"archive", true),
            &fixture.archive,
            SystemTime::now(),
        )
        .expect_err("mismatch");

    assert_eq!(code_of(&error), Some(ErrorCode::DigestMismatch));
    assert!(fixture.store.list().expect("list").is_empty());
}
