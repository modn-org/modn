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
