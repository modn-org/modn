use super::folders::attribute;
use crate::scan::{DetectedMod, IntegrityStatus, OwnedFileCheck, ScanRoot};
use std::fs;
use std::path::{Path, PathBuf};

const FILES: [&str; 2] = ["Kit/main.lua", "Kit/assets/card.png"];

fn owned(relative: &str, package: &str, status: IntegrityStatus) -> OwnedFileCheck {
    OwnedFileCheck {
        root: ScanRoot::Game,
        relative_path: relative.to_owned(),
        package_id: package.to_owned(),
        status,
        expected_blake3: String::new(),
        expected_bytes: 0,
    }
}

fn intact(package: &str) -> Vec<OwnedFileCheck> {
    FILES
        .iter()
        .map(|file| owned(file, package, IntegrityStatus::Intact))
        .collect()
}

fn write(game: &Path, relative: &str) {
    let path = game.join(relative);
    fs::create_dir_all(path.parent().expect("parent")).expect("folders");
    fs::write(path, b"bytes").expect("file");
}

fn game() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("tempdir");
    let game = dir.path().canonicalize().expect("canonical game");
    for file in FILES {
        write(&game, file);
    }
    (dir, game)
}

fn kit(game: &Path, records: &[OwnedFileCheck]) -> DetectedMod {
    let mut mods = [DetectedMod {
        kind: "mod".to_owned(),
        relative_path: PathBuf::from("Kit"),
        root: ScanRoot::Game,
        managed: false,
        generated: false,
        package_id: None,
        integrity: None,
    }];
    attribute(&mut mods, records, game, None);
    let [kit] = mods;
    kit
}

#[test]
fn a_folder_of_recorded_files_belongs_to_their_package() {
    let (_dir, game) = game();
    let kit = kit(&game, &intact("one"));
    assert!(kit.managed);
    assert_eq!(kit.package_id.as_deref(), Some("one"));
    assert_eq!(kit.integrity, Some(IntegrityStatus::Intact));
}

#[test]
fn one_more_file_or_folder_keeps_the_folder_unmanaged() {
    let (_dir, game) = game();
    write(&game, "Kit/assets/mine.png");
    assert!(!kit(&game, &intact("one")).managed);
    fs::remove_file(game.join("Kit/assets/mine.png")).expect("remove");
    assert!(kit(&game, &intact("one")).managed);
    fs::create_dir(game.join("Kit/saves")).expect("folder");
    assert!(!kit(&game, &intact("one")).managed);
}

#[test]
fn a_folder_with_a_similar_name_does_not_match() {
    let (_dir, game) = game();
    let similar = owned("Kit-2/main.lua", "two", IntegrityStatus::Intact);
    assert!(!kit(&game, std::slice::from_ref(&similar)).managed);
    let mut records = intact("one");
    records.insert(0, similar);
    records.push(owned("Kits/main.lua", "three", IntegrityStatus::Missing));
    let kit = kit(&game, &records);
    assert_eq!(kit.package_id.as_deref(), Some("one"));
    assert_eq!(kit.integrity, Some(IntegrityStatus::Intact));
}

#[test]
fn a_record_of_the_other_root_does_not_match() {
    let (_dir, game) = game();
    let mut records = intact("one");
    for record in &mut records {
        record.root = ScanRoot::Content;
    }
    assert!(!kit(&game, &records).managed);
}

#[test]
fn a_changed_or_missing_file_marks_the_folder_as_modified() {
    for status in [IntegrityStatus::Modified, IntegrityStatus::Missing] {
        let (_dir, game) = game();
        let mut records = intact("one");
        records[1].status = status;
        if status == IntegrityStatus::Missing {
            fs::remove_file(game.join(FILES[1])).expect("remove");
        }
        let kit = kit(&game, &records);
        assert!(kit.managed, "{status:?}");
        assert_eq!(kit.integrity, Some(IntegrityStatus::Modified), "{status:?}");
    }
}

#[test]
fn a_folder_without_a_recorded_file_is_unmanaged() {
    let (_dir, game) = game();
    for file in FILES {
        fs::remove_file(game.join(file)).expect("remove");
    }
    assert!(!kit(&game, &intact("one")).managed);
}

#[test]
fn a_folder_of_two_packages_names_neither() {
    let (_dir, game) = game();
    let mut records = intact("one");
    records[1].package_id = "two".to_owned();
    let kit = kit(&game, &records);
    assert!(kit.managed);
    assert_eq!(kit.package_id, None);
}
