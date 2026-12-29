use super::*;
use tempfile::tempdir;

fn blake3_of(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

#[test]
fn remove_witness_accepts_a_missing_file() {
    let dir = tempdir().expect("temp");
    let path = dir.path().join("gone.tmp");
    remove_witness(&path).expect("missing witness counts as removed");
    fs::write(&path, b"x").expect("write");
    remove_witness(&path).expect("remove");
    assert!(!path.exists());
}

#[test]
fn file_matches_needs_a_regular_file_with_the_digest() {
    let dir = tempdir().expect("temp");
    let path = dir.path().join("a.txt");
    assert!(!file_matches(&path, &blake3_of(b"a")).expect("missing"));
    fs::write(&path, b"a").expect("write");
    assert!(file_matches(&path, &blake3_of(b"a")).expect("match"));
    assert!(!file_matches(&path, &blake3_of(b"b")).expect("other digest"));
    assert!(!file_matches(dir.path(), &blake3_of(b"a")).expect("a directory"));
}

#[test]
fn keep_links_the_destination_and_checks_its_digest() {
    let dir = tempdir().expect("temp");
    let dest = dir.path().join("a.txt");
    fs::write(&dest, b"old").expect("write");
    let witness = dir.path().join("a.backup");
    assert!(keep(&dest, &witness, &blake3_of(b"old")).expect("keep"));
    assert!(same_file::is_same_file(&dest, &witness).expect("same file"));

    let other = dir.path().join("a.tmp");
    assert!(
        !keep(&dest, &other, &blake3_of(b"new")).expect("keep"),
        "a changed file is not a verified witness"
    );
    assert!(dest.exists(), "keep never removes the destination");
}

#[test]
fn place_copies_verifies_and_links() {
    let dir = tempdir().expect("temp");
    let staged = dir.path().join("0.bin");
    fs::write(&staged, b"new").expect("write");
    let witness = dir.path().join("a.tmp");
    let dest = dir.path().join("a.txt");

    let placed = place(&staged, &witness, &dest, 3, &blake3_of(b"new")).expect("io");
    assert_eq!(placed, Ok(()));
    assert_eq!(fs::read(&dest).expect("dest"), b"new");
    assert!(same_file::is_same_file(&witness, &dest).expect("same file"));
}

#[test]
fn place_refuses_a_wrong_size_or_digest_before_the_destination_exists() {
    let dir = tempdir().expect("temp");
    let staged = dir.path().join("0.bin");
    fs::write(&staged, b"new").expect("write");
    let dest = dir.path().join("a.txt");

    let size = place(
        &staged,
        &dir.path().join("s.tmp"),
        &dest,
        4,
        &blake3_of(b"new"),
    );
    assert_eq!(size.expect("io"), Err(PlaceFailure::StagedSize));
    let hash = place(
        &staged,
        &dir.path().join("d.tmp"),
        &dest,
        3,
        &blake3_of(b"bad"),
    );
    assert_eq!(hash.expect("io"), Err(PlaceFailure::StagedDigest));
    assert!(
        !dest.exists(),
        "a refused place never links the destination"
    );
}

#[test]
fn place_restore_keeps_the_restore_wording() {
    let dir = tempdir().expect("temp");
    let staged = dir.path().join("0.bin");
    fs::write(&staged, b"new").expect("write");
    let error = place_restore(
        &staged,
        &dir.path().join("a.restore"),
        &dir.path().join("a.txt"),
        9,
        &blake3_of(b"new"),
    )
    .expect_err("size mismatch");
    assert_eq!(error.to_string(), "restore staging size mismatch");
}

#[cfg(unix)]
#[test]
fn symlinked_witness_in_restore_or_toggle_recovery_returns_conflict() {
    use crate::error::{code_of, ErrorCode};
    use std::os::unix::fs::symlink;

    let dir = tempdir().expect("temp");
    let outside = dir.path().join("outside.txt");
    fs::write(&outside, b"old").expect("outside");
    let dest = dir.path().join("a.txt");
    fs::write(&dest, b"new").expect("dest");

    let backup = WitnessSlots::Restore
        .backup(&dest, "txn-sym", 0)
        .expect("backup path");
    symlink(&outside, &backup).expect("symlink backup witness");

    let error = recover_replace(
        "txn-sym",
        JournalStatus::Pending,
        WitnessSlots::Restore,
        "profile toggle",
        &dest,
        0,
        &blake3_of(b"old"),
        Some(&blake3_of(b"new")),
    )
    .expect_err("symlinked backup witness must refuse");
    assert_eq!(code_of(&error), Some(ErrorCode::Conflict));
    assert_eq!(fs::read(&dest).expect("dest preserved"), b"new");

    let dest2 = dir.path().join("b.txt");
    let staged = WitnessSlots::Restore
        .staged(&dest2, "txn-sym2", 0)
        .expect("staged path");
    symlink(&outside, &staged).expect("symlink staged witness");
    let error = recover_create(
        "txn-sym2",
        JournalStatus::Pending,
        WitnessSlots::Restore,
        "profile toggle",
        &dest2,
        0,
        &blake3_of(b"old"),
    )
    .expect_err("symlinked staged witness must refuse");
    assert_eq!(code_of(&error), Some(ErrorCode::Conflict));
    assert!(fs::symlink_metadata(&staged).is_ok());
}

#[test]
fn recover_create_removes_partial_staged_copy_when_destination_is_absent() {
    use crate::error::{code_of, ErrorCode};

    let dir = tempdir().expect("temp");
    let dest_restore = dir.path().join("restore.txt");
    let staged_restore = WitnessSlots::Restore
        .staged(&dest_restore, "txn-part1", 0)
        .expect("restore staged path");
    fs::write(&staged_restore, b"pa").expect("write partial restore copy");

    let dest_override = dir.path().join("override.txt");
    let staged_override = WitnessSlots::Override
        .staged(&dest_override, "txn-part2", 0)
        .expect("override staged path");
    fs::write(&staged_override, b"").expect("write empty override copy");

    recover_create(
        "txn-part1",
        JournalStatus::Pending,
        WitnessSlots::Restore,
        "profile toggle",
        &dest_restore,
        0,
        &blake3_of(b"payload"),
    )
    .expect("partial restore copy without destination must clean up");
    assert!(fs::symlink_metadata(&staged_restore).is_err());
    assert!(!dest_restore.exists());

    recover_create(
        "txn-part2",
        JournalStatus::Pending,
        WitnessSlots::Override,
        "profile switch",
        &dest_override,
        0,
        &blake3_of(b"payload"),
    )
    .expect("partial override copy without destination must clean up");
    assert!(fs::symlink_metadata(&staged_override).is_err());
    assert!(!dest_override.exists());

    let dest_edited = dir.path().join("edited.txt");
    fs::write(&dest_edited, b"edited").expect("write changed dest");
    let staged_edited = WitnessSlots::Restore
        .staged(&dest_edited, "txn-edited", 0)
        .expect("edited staged path");
    fs::write(&staged_edited, b"payload").expect("write staged copy");

    let error = recover_create(
        "txn-edited",
        JournalStatus::Pending,
        WitnessSlots::Restore,
        "profile toggle",
        &dest_edited,
        0,
        &blake3_of(b"payload"),
    )
    .expect_err("changed destination must still conflict");
    assert_eq!(code_of(&error), Some(ErrorCode::Conflict));
    assert_eq!(fs::read(&dest_edited).expect("dest kept"), b"edited");
    assert_eq!(fs::read(&staged_edited).expect("staged kept"), b"payload");
}
