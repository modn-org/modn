use super::{attribute, RecordedEntry};
use crate::scan::{DetectedMod, IntegrityStatus, ScanRoot};
use std::fs;
use std::path::{Path, PathBuf};

static PACKAGE: &str = "recorded-package";

fn detected(root: ScanRoot, relative: &str) -> DetectedMod {
    DetectedMod {
        kind: "legacy-archive".to_owned(),
        relative_path: PathBuf::from(relative),
        root,
        managed: false,
        generated: false,
        package_id: None,
        integrity: None,
    }
}

fn record<'a>(
    root: ScanRoot,
    relative_path: &'a str,
    status: IntegrityStatus,
) -> RecordedEntry<'a, &'static str> {
    RecordedEntry {
        record: &PACKAGE,
        root,
        relative_path,
        status,
    }
}

fn write(base: &Path, relative: &str, bytes: &[u8]) {
    let path = base.join(relative);
    fs::create_dir_all(path.parent().expect("parent")).expect("folders");
    fs::write(path, bytes).expect("file");
}

fn run(
    base: &Path,
    records: &[RecordedEntry<'_, &'static str>],
    mut mods: Vec<DetectedMod>,
) -> Vec<DetectedMod> {
    attribute(&mut mods, records, base, None, |detected, package| {
        detected.managed = true;
        detected.package_id = Some((*package).to_owned());
    });
    mods
}

#[test]
fn exact_path_match_marks_the_detected_entry() {
    let dir = tempfile::tempdir().expect("tempdir");
    write(dir.path(), "archive/pc/mod/owned.archive", b"owned");
    let records = [record(
        ScanRoot::Game,
        "archive/pc/mod/owned.archive",
        IntegrityStatus::Intact,
    )];
    let mods = run(
        dir.path(),
        &records,
        vec![detected(ScanRoot::Game, "archive/pc/mod/owned.archive")],
    );
    assert!(mods[0].managed);
    assert_eq!(mods[0].package_id.as_deref(), Some(PACKAGE));
}

#[test]
fn missing_and_unsafe_records_are_not_attributed() {
    let dir = tempfile::tempdir().expect("tempdir");
    write(dir.path(), "archive/pc/mod/owned.archive", b"owned");
    for status in [IntegrityStatus::Missing, IntegrityStatus::Unsafe] {
        let records = [record(
            ScanRoot::Game,
            "archive/pc/mod/owned.archive",
            status,
        )];
        let mods = run(
            dir.path(),
            &records,
            vec![detected(ScanRoot::Game, "archive/pc/mod/owned.archive")],
        );
        assert!(!mods[0].managed, "{status:?} must not attribute");
    }
}

#[test]
fn unreadable_record_matches_only_an_exact_path() {
    let dir = tempfile::tempdir().expect("tempdir");
    write(dir.path(), "archive/pc/mod/owned.archive", b"owned");
    let records = [record(
        ScanRoot::Game,
        "archive/pc/mod/owned.archive",
        IntegrityStatus::Unreadable,
    )];
    let exact = run(
        dir.path(),
        &records,
        vec![detected(ScanRoot::Game, "archive/pc/mod/owned.archive")],
    );
    assert!(exact[0].managed);
    assert_eq!(exact[0].package_id.as_deref(), Some(PACKAGE));

    let alias = run(
        dir.path(),
        &records,
        vec![detected(ScanRoot::Game, "archive/pc/mod/OWNED.archive")],
    );
    assert!(
        !alias[0].managed,
        "an unreadable record must not match through a case alias"
    );
}

#[cfg(windows)]
#[test]
fn same_file_case_alias_matches_a_single_candidate() {
    let dir = tempfile::tempdir().expect("tempdir");
    write(dir.path(), "archive/pc/mod/owned.archive", b"owned");
    let records = [record(
        ScanRoot::Game,
        "archive/pc/mod/owned.archive",
        IntegrityStatus::Intact,
    )];
    let mods = run(
        dir.path(),
        &records,
        vec![detected(ScanRoot::Game, "archive/pc/mod/OWNED.archive")],
    );
    assert!(mods[0].managed);
    assert_eq!(mods[0].package_id.as_deref(), Some(PACKAGE));
}

#[cfg(windows)]
#[test]
fn exact_path_wins_over_ambiguous_aliases() {
    let dir = tempfile::tempdir().expect("tempdir");
    write(dir.path(), "archive/pc/mod/owned.archive", b"owned");
    let records = [record(
        ScanRoot::Game,
        "archive/pc/mod/owned.archive",
        IntegrityStatus::Intact,
    )];
    let mods = run(
        dir.path(),
        &records,
        vec![
            detected(ScanRoot::Game, "archive/pc/mod/OWNED.archive"),
            detected(ScanRoot::Game, "archive/pc/mod/owned.archive"),
        ],
    );
    assert!(!mods[0].managed);
    assert!(mods[1].managed);
}

#[cfg(windows)]
#[test]
fn multiple_ambiguous_aliases_are_not_attributed() {
    let dir = tempfile::tempdir().expect("tempdir");
    write(dir.path(), "archive/pc/mod/owned.archive", b"owned");
    let records = [record(
        ScanRoot::Game,
        "archive/pc/mod/owned.archive",
        IntegrityStatus::Intact,
    )];
    let mods = run(
        dir.path(),
        &records,
        vec![
            detected(ScanRoot::Game, "archive/pc/mod/OWNED.archive"),
            detected(ScanRoot::Game, "archive/pc/mod/Owned.archive"),
        ],
    );
    assert!(mods.iter().all(|entry| !entry.managed));
}
