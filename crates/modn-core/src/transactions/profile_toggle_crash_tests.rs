use super::install::Fault;
use super::journal::{lock_store, restore_path, temp_path};
use super::profile_materialize::{active_profile_id, commit_materialize, WriteBack};
use super::restore_tests::Fixture;
use std::fs;

fn crash_toggle(fixture: &mut Fixture, package: &str, enabled: bool) -> String {
    let _guard = lock_store(&fixture.store).expect("lock");
    let result = fixture.store.profile_toggle_with_fault_locked(
        &fixture.game,
        "default",
        package,
        enabled,
        Some(Fault::CrashAfter(1)),
    );
    assert!(result.is_err(), "the injected stop must fail");
    let pending = fixture.store.pending().expect("pending");
    assert_eq!(pending.len(), 1);
    pending[0].id.clone()
}

fn enabled(fixture: &Fixture, package: &str) -> bool {
    fixture
        .store
        .connection
        .query_row(
            "SELECT enabled FROM profile_packages WHERE package_id=?1",
            [package],
            |row| row.get::<_, i64>(0),
        )
        .expect("membership")
        != 0
}

#[test]
fn profile_toggle_crash_before_commit_rolls_back_to_winner() {
    let mut fixture = Fixture::new();
    fixture.install("first", b"first-bytes");
    let second = fixture.install("second", b"second-bytes");

    let id = crash_toggle(&mut fixture, &second.id, false);
    assert_eq!(fixture.bytes(), b"first-bytes");
    assert!(restore_path(&fixture.path(), &id, 0)
        .expect("restore")
        .is_file());

    assert_eq!(fixture.store.recover().expect("recover"), 1);
    assert_eq!(fixture.bytes(), b"second-bytes");
    assert_eq!(fixture.winner(), Some(second.id.clone()));
    assert!(enabled(&fixture, &second.id));
    assert!(!restore_path(&fixture.path(), &id, 0)
        .expect("restore")
        .exists());
    assert!(!temp_path(&fixture.path(), &id, 0).expect("temp").exists());
    assert_eq!(fixture.pending(), 0);
}

#[test]
fn profile_toggle_crash_after_commit_keeps_claimant() {
    let mut fixture = Fixture::new();
    let first = fixture.install("first", b"first-bytes");
    let second = fixture.install("second", b"second-bytes");
    let profile = active_profile_id(&fixture.store, &fixture.game).expect("profile");

    let id = crash_toggle(&mut fixture, &second.id, false);
    commit_materialize(
        &mut fixture.store,
        &id,
        &WriteBack::Toggle {
            profile_id: profile,
            package: second.id.clone(),
            enabled: false,
            joins: false,
        },
    )
    .expect("commit");

    assert_eq!(fixture.store.recover().expect("recover"), 1);
    assert_eq!(fixture.bytes(), b"first-bytes");
    assert_eq!(fixture.winner(), Some(first.id.clone()));
    assert!(!enabled(&fixture, &second.id));
    assert!(!restore_path(&fixture.path(), &id, 0)
        .expect("restore")
        .exists());
    assert_eq!(fixture.pending(), 0);
}

#[test]
fn profile_toggle_crash_enable_create_rolls_back_to_absent() {
    let mut fixture = Fixture::new();
    let only = fixture.install("only", b"only-bytes");
    fixture
        .store
        .profile_toggle(&fixture.game, "default", &only.id, false)
        .expect("disable");
    assert!(!fixture.path().exists());

    let id = crash_toggle(&mut fixture, &only.id, true);
    assert_eq!(fixture.bytes(), b"only-bytes");

    assert_eq!(fixture.store.recover().expect("recover"), 1);
    assert!(!fixture.path().exists());
    assert!(!enabled(&fixture, &only.id));
    assert_eq!(fixture.pending(), 0);
    assert!(!restore_path(&fixture.path(), &id, 0)
        .expect("restore")
        .exists());
}

#[test]
fn profile_toggle_crash_enable_replace_rolls_back_to_lower_claimant() {
    let mut fixture = Fixture::new();
    fixture.install("first", b"first-bytes");
    let second = fixture.install("second", b"second-bytes");
    fixture
        .store
        .profile_toggle(&fixture.game, "default", &second.id, false)
        .expect("disable second");
    assert_eq!(fixture.bytes(), b"first-bytes");

    let id = crash_toggle(&mut fixture, &second.id, true);
    assert_eq!(fixture.bytes(), b"second-bytes");

    assert_eq!(fixture.store.recover().expect("recover"), 1);
    assert_eq!(fixture.bytes(), b"first-bytes");
    assert!(!enabled(&fixture, &second.id));
    assert_eq!(fixture.pending(), 0);
    assert!(!temp_path(&fixture.path(), &id, 0).expect("temp").exists());
}

#[test]
fn profile_toggle_crash_removes_witnesses_after_commit_cleanup() {
    let mut fixture = Fixture::new();
    fixture.install("first", b"first-bytes");
    let second = fixture.install("second", b"second-bytes");
    let id = crash_toggle(&mut fixture, &second.id, false);
    let witness = temp_path(&fixture.path(), &id, 0).expect("temp");
    assert!(witness.is_file());

    fixture.store.recover().expect("recover");
    assert!(fs::symlink_metadata(&witness).is_err());
}

#[test]
fn profile_toggle_crash_enable_create_prunes_new_directories() {
    use crate::archive::inspect;
    use crate::planning::{InstallPlan, PlanStatus, PlannedFile};
    use std::fs::File;
    use std::io::Write;
    use tempfile::tempdir;
    use zip::write::SimpleFileOptions;

    let mut fixture = Fixture::new();
    let preexisting = fixture.game.join("preexisting");
    fs::create_dir_all(&preexisting).expect("preexisting dir");

    let archive_dir = tempdir().expect("archive dir");
    let archive = archive_dir.path().join("nested.zip");
    {
        let mut zip = zip::ZipWriter::new(File::create(&archive).expect("zip"));
        zip.start_file("pack/deep.plugin", SimpleFileOptions::default())
            .expect("entry");
        zip.write_all(b"nested-bytes").expect("bytes");
        zip.finish().expect("finish");
    }
    let checked = inspect(&archive).expect("inspect");
    let dest = "preexisting/created_dir/deep/item.plugin";
    let proposal = InstallPlan {
        archive_blake3: checked.blake3,
        game_installation: fixture.game.clone(),
        status: PlanStatus::Reviewable,
        metadata_only: true,
        operations: vec![PlannedFile {
            source: "pack/deep.plugin".into(),
            destination: dest.into(),
            bytes: checked.files[0].bytes,
            kind: "file-copy".into(),
            owned_directory: None,
            root: "game".into(),
        }],
        blockers: Vec::new(),
        skipped_generated_files: Vec::new(),
        kept_settings: Vec::new(),
        settings_folders: Vec::new(),
        content_base: None,
        content_root: None,
        overrides: Vec::new(),
    };
    let game = fixture.game.clone();
    let package = fixture
        .store
        .install_operations_zip(&game, &archive, &proposal)
        .expect("install");
    let cache = fixture.store.state_root.join("cache");
    fs::create_dir_all(&cache).expect("cache");
    fs::copy(&archive, cache.join("test-game#nested#1.0#0000000.zip")).expect("cache");

    fixture
        .store
        .profile_toggle(&fixture.game, "default", &package.id, false)
        .expect("disable");
    assert_eq!(fixture.store.recover().expect("prune after disable"), 0);
    assert!(!preexisting.join("created_dir").exists());

    crash_toggle(&mut fixture, &package.id, true);
    assert!(preexisting.join("created_dir/deep/item.plugin").is_file());

    assert_eq!(fixture.store.recover().expect("recover"), 1);
    assert!(!preexisting.join("created_dir").exists());
    assert!(preexisting.is_dir());
    assert!(fixture.game.join("addons").is_dir());
    assert!(!enabled(&fixture, &package.id));
}

#[test]
fn profile_toggle_crash_during_enable_copy_recovers_and_allows_retry() {
    let mut fixture = Fixture::new();
    let only = fixture.install("only", b"only-bytes");
    fixture
        .store
        .profile_toggle(&fixture.game, "default", &only.id, false)
        .expect("disable");
    assert!(!fixture.path().exists());

    let id = crash_toggle(&mut fixture, &only.id, true);
    let restore = restore_path(&fixture.path(), &id, 0).expect("restore path");
    fs::remove_file(fixture.path()).expect("simulate pre-link destination absence");
    fs::remove_file(&restore).expect("unlink full witness");
    fs::write(&restore, b"only").expect("write partial witness copy");

    assert_eq!(fixture.store.recover().expect("recover partial copy"), 1);
    assert!(fs::symlink_metadata(&restore).is_err());
    assert!(!fixture.path().exists());
    assert!(!enabled(&fixture, &only.id));
    assert_eq!(fixture.pending(), 0);

    fixture
        .store
        .profile_toggle(&fixture.game, "default", &only.id, true)
        .expect("retry enable succeeds after recovering partial copy");
    assert_eq!(fixture.bytes(), b"only-bytes");
    assert!(enabled(&fixture, &only.id));
}
