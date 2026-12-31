use super::ownership_key;
use super::verified_members::{
    member_digests, missing_archive_error, missing_switch_error, take_archive_reads, Member,
    MemberCheck, MemberProblem, MemberStatus, VerifiedMembers,
};
use crate::archive::ArchiveFormat;
use crate::error::{code_of, ErrorCode};
use crate::progress::{CancellationToken, OperationControl};
use crate::state::Store;
use rusqlite::params;
use sevenz_rust2::{ArchiveEntry, ArchiveWriter, SourceReader};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use tempfile::{tempdir, TempDir};
use zip::write::SimpleFileOptions;

const GAME_ID: &str = "test-game";
const ENTRY: &str = "pack/mod.plugin";
const DESTINATION: &str = "addons/mod.plugin";

struct Fixture {
    _dir: TempDir,
    store: Store,
    game: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempdir().expect("fixture");
        let game = dir.path().join("game");
        fs::create_dir_all(game.join("addons")).expect("addons");
        let game = game.canonicalize().expect("canonical game");
        let store = Store::open(&dir.path().join("state/state.sqlite")).expect("state");
        store
            .connection
            .execute(
                "INSERT INTO game_installations(game_id,path,source) VALUES (?1,?2,'manual')",
                params![GAME_ID, game.to_string_lossy().as_ref()],
            )
            .expect("installation");
        Self {
            _dir: dir,
            store,
            game,
        }
    }

    fn game_text(&self) -> String {
        self.game.to_string_lossy().into_owned()
    }

    fn cache_root(&self) -> PathBuf {
        self.store.state_root.join("cache")
    }

    fn cached(&self, name: &str, extension: &str) -> PathBuf {
        self.cache_root()
            .join(format!("{GAME_ID}#{name}#1.0#0000000.{extension}"))
    }

    fn pin_package(&self, name: &str, pin: &str) {
        self.store
            .connection
            .execute(
                "INSERT INTO managed_packages(id,game_path,archive_blake3) VALUES (?1,?2,?3)",
                params![name, self.game_text(), format!("blake3:{pin}")],
            )
            .expect("package");
    }

    fn package_zip(&self, name: &str, extension: &str, contents: &[u8]) -> PathBuf {
        let path = self.cached(name, extension);
        write_zip(&path, ENTRY, contents);
        self.pin_package(name, &file_digest(&path));
        path
    }

    fn package_7z(&self, name: &str, entries: &[(&str, &[u8])]) -> PathBuf {
        let path = self.cached(name, "7z");
        write_7z_solid(&path, entries);
        self.pin_package(name, &file_digest(&path));
        path
    }
}

fn digest(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

fn file_digest(path: &Path) -> String {
    digest(&fs::read(path).expect("archive bytes"))
}

fn write_zip(path: &Path, entry: &str, contents: &[u8]) {
    write_zip_entries(path, &[(entry, contents)]);
}

fn write_zip_entries(path: &Path, entries: &[(&str, &[u8])]) {
    fs::create_dir_all(path.parent().expect("parent")).expect("cache");
    let mut zip = zip::ZipWriter::new(File::create(path).expect("zip"));
    for (entry, contents) in entries {
        zip.start_file(*entry, SimpleFileOptions::default())
            .expect("entry");
        zip.write_all(contents).expect("bytes");
    }
    zip.finish().expect("finish");
}

fn write_7z_solid(path: &Path, entries: &[(&str, &[u8])]) {
    fs::create_dir_all(path.parent().expect("parent")).expect("cache");
    let mut writer = ArchiveWriter::create(path).expect("7z writer");
    let files = entries
        .iter()
        .map(|(entry, _)| ArchiveEntry::new_file(entry));
    let sources = entries
        .iter()
        .map(|(_, bytes)| SourceReader::new(Cursor::new(*bytes)));
    writer
        .push_archive_entries(files.collect(), sources.collect())
        .expect("solid 7z members");
    writer.finish().expect("complete 7z");
}

fn member<'a>(package_id: &'a str, entry: &'a str, bytes: u64, blake3: &'a str) -> Member<'a> {
    Member {
        package_id,
        destination: DESTINATION,
        archive_entry: entry,
        bytes,
        blake3,
    }
}

fn control() -> OperationControl {
    OperationControl::default()
}

fn cancelled_control() -> OperationControl {
    let token = CancellationToken::new();
    token.cancel();
    OperationControl::new(token, |_| {})
}

fn assert_cancelled(error: &anyhow::Error) {
    assert!(
        error.downcast_ref::<crate::progress::Cancelled>().is_some(),
        "{error:#}"
    );
    assert_eq!(code_of(error), Some(ErrorCode::Cancelled));
}

fn switch_claim(
    fixture: &Fixture,
    package: &str,
    destination: &str,
    archive_entry: &str,
    bytes: u64,
    recorded: &str,
) {
    for (name, active) in [("default", 1), ("target", 0)] {
        fixture
            .store
            .connection
            .execute(
                "INSERT INTO profiles(id,game_path,name,active) VALUES (?1,?2,?3,?4)",
                params![format!("profile-{name}"), fixture.game_text(), name, active],
            )
            .expect("profile");
    }
    fixture
        .store
        .connection
        .execute(
            "INSERT INTO profile_packages(profile_id,package_id,priority,enabled)
             VALUES ('profile-target',?1,0,1)",
            [package],
        )
        .expect("membership");
    fixture
        .store
        .connection
        .execute(
            "INSERT INTO file_claims
             (package_id,game_path,root,path_key,relative_path,archive_entry,blake3,bytes)
             VALUES (?1,?2,'game',?3,?4,?5,?6,?7)",
            params![
                package,
                fixture.game_text(),
                ownership_key(destination),
                destination,
                archive_entry,
                recorded,
                i64::try_from(bytes).expect("size")
            ],
        )
        .expect("claim");
}

#[test]
fn check_reports_missing_and_unverified_archives() {
    let fixture = Fixture::new();
    fixture.pin_package("missing", &"0".repeat(64));
    let unverified = fixture.package_zip("unverified", "zip", b"good");
    write_zip(&unverified, ENTRY, b"changed");
    let expected = digest(b"good");
    let control = control();
    let mut members = VerifiedMembers::new(&fixture.store);
    for package in ["missing", "unverified"] {
        for check in [MemberCheck::Metadata, MemberCheck::Digest] {
            let status = members
                .check(member(package, ENTRY, 4, &expected), check, &control)
                .expect("check");
            assert_eq!(
                status,
                MemberStatus::Unavailable(MemberProblem::MissingArchive),
                "{package} {check:?}"
            );
        }
    }
    let staging = tempdir().expect("staging");
    let error = members
        .stage_all(
            &[member("missing", ENTRY, 4, &expected)],
            &[0],
            staging.path(),
            &control,
        )
        .expect_err("missing archive");
    assert_eq!(code_of(&error), Some(ErrorCode::ProfileArchiveMissing));
    assert_eq!(
        format!("{error:#}"),
        format!("{:#}", missing_archive_error("missing", DESTINATION))
    );
    assert_eq!(
        format!("{error:#}"),
        "PROFILE_ARCHIVE_MISSING: package missing has no verified archive in the cache to restore addons/mod.plugin; run 'modn cache show' or reacquire the package"
    );
}

#[test]
fn check_and_stage_refuse_non_installable_archive() {
    let fixture = Fixture::new();
    let path = fixture.package_zip("jar", "jar", b"good");
    let expected = digest(b"good");
    let control = control();
    let mut members = VerifiedMembers::new(&fixture.store);
    for check in [MemberCheck::Metadata, MemberCheck::Digest] {
        let status = members
            .check(member("jar", ENTRY, 4, &expected), check, &control)
            .expect("check");
        assert_eq!(
            status,
            MemberStatus::Unavailable(MemberProblem::NotInstallable(ArchiveFormat::Jar))
        );
    }
    let staging = tempdir().expect("staging");
    let method_error = members
        .stage_all(
            &[member("jar", ENTRY, 4, &expected)],
            &[0],
            staging.path(),
            &control,
        )
        .expect_err("method refusal");
    assert_eq!(
        code_of(&method_error),
        Some(ErrorCode::ProfileArchiveMissing)
    );
    let message = format!("{method_error:#}");
    assert!(
        message.contains("archive format cannot be installed"),
        "{message}"
    );
    let error = member_digests(&path, &[(ENTRY, 4)], &control).expect_err("digest refusal");
    assert!(format!("{error:#}").contains("archive format cannot be installed"));
    assert_eq!(code_of(&error), None);
}

#[test]
fn check_reports_missing_entry_and_size_mismatch_in_both_modes() {
    let fixture = Fixture::new();
    fixture.package_zip("pack", "zip", b"good");
    let control = control();
    let expected = digest(b"good");
    let mut members = VerifiedMembers::new(&fixture.store);
    for check in [MemberCheck::Metadata, MemberCheck::Digest] {
        let missing = members
            .check(
                member("pack", "pack/absent.plugin", 4, &expected),
                check,
                &control,
            )
            .expect("check");
        assert_eq!(
            missing,
            MemberStatus::Unavailable(MemberProblem::MissingEntry)
        );
        let changed = members
            .check(member("pack", ENTRY, 5, &expected), check, &control)
            .expect("check");
        assert_eq!(
            changed,
            MemberStatus::Unavailable(MemberProblem::SizeMismatch)
        );
    }
    let error = super::verified_members::missing_member_error(
        &member("pack", "pack/absent.plugin", 4, &expected),
        MemberProblem::MissingEntry,
    );
    assert_eq!(code_of(&error), Some(ErrorCode::ProfileArchiveMissing));
    let message = format!("{error:#}");
    assert!(
        message.contains("from archive entry pack/absent.plugin: archive entry is missing;"),
        "{message}"
    );
}

#[test]
fn metadata_ignores_digest_but_digest_check_rejects_mismatch_for_zip_and_sevenz() {
    let fixture = Fixture::new();
    fixture.package_zip("zip", "zip", b"good");
    fixture.package_7z(
        "pack7z",
        &[("pack/other.plugin", b"drain"), (ENTRY, b"good")],
    );
    let wrong = digest(b"evil");
    let expected = digest(b"good");
    let control = control();
    let mut members = VerifiedMembers::new(&fixture.store);
    for package in ["zip", "pack7z"] {
        let mismatched = member(package, ENTRY, 4, &wrong);
        let metadata = members
            .check(mismatched, MemberCheck::Metadata, &control)
            .expect("metadata");
        assert_eq!(metadata, MemberStatus::Verified { digest: None });
        let digest_check = members
            .check(mismatched, MemberCheck::Digest, &control)
            .expect("digest");
        assert_eq!(
            digest_check,
            MemberStatus::Unavailable(MemberProblem::DigestMismatch)
        );
        let verified = members
            .check(
                member(package, ENTRY, 4, &expected),
                MemberCheck::Digest,
                &control,
            )
            .expect("digest");
        assert_eq!(
            verified,
            MemberStatus::Verified {
                digest: Some(expected.clone())
            }
        );
    }
    let staging = tempdir().expect("staging");
    let error = members
        .stage_all(
            &[member("zip", ENTRY, 4, &wrong)],
            &[0],
            staging.path(),
            &control,
        )
        .expect_err("staged digest mismatch");
    assert!(format!("{error:#}").contains("archive entry changed"));
}

#[test]
fn member_digests_hashes_zip_and_sevenz_members_without_extraction() {
    let fixture = Fixture::new();
    let zip = fixture.cached("zip", "zip");
    write_zip_entries(
        &zip,
        &[("pack/a.plugin", b"alpha"), ("pack/b.plugin", b"beta")],
    );
    let sevenz = fixture.cached("sevenz", "7z");
    write_7z_solid(
        &sevenz,
        &[("pack/a.plugin", b"alpha"), ("pack/b.plugin", b"beta")],
    );
    let control = control();
    let requests = [("pack/b.plugin", 4), ("pack/a.plugin", 5)];
    let expected = vec![digest(b"beta"), digest(b"alpha")];
    assert_eq!(
        member_digests(&zip, &requests, &control).expect("zip digests"),
        expected
    );
    assert_eq!(
        member_digests(&sevenz, &requests, &control).expect("7z digests"),
        expected
    );
    assert_eq!(
        member_digests(&sevenz, &[("pack/b.plugin", 4)], &control).expect("7z drain"),
        vec![digest(b"beta")]
    );
    assert!(member_digests(&zip, &[("pack/absent.plugin", 1)], &control).is_err());
    assert!(member_digests(&sevenz, &[("pack/absent.plugin", 1)], &control).is_err());
}

#[test]
fn member_digests_and_digest_checks_preserve_cancellation() {
    let fixture = Fixture::new();
    let zip = fixture.cached("zip", "zip");
    write_zip(&zip, ENTRY, b"good");
    let sevenz = fixture.cached("sevenz", "7z");
    write_7z_solid(&sevenz, &[(ENTRY, b"good")]);
    let cancelled = cancelled_control();
    for archive in [&zip, &sevenz] {
        let error =
            member_digests(archive, &[(ENTRY, 4)], &cancelled).expect_err("cancelled digests");
        assert_cancelled(&error);
    }
    let package_fixture = Fixture::new();
    package_fixture.package_zip("pack", "zip", b"good");
    package_fixture.package_7z("pack7z", &[(ENTRY, b"good")]);
    let expected = digest(b"good");
    let mut members = VerifiedMembers::new(&package_fixture.store);
    let pack = member("pack", ENTRY, 4, &expected);
    for package in ["pack", "pack7z"] {
        let error = members
            .check(
                member(package, ENTRY, 4, &expected),
                MemberCheck::Digest,
                &cancelled,
            )
            .expect_err("cancelled check");
        assert_cancelled(&error);
    }
    let staging = tempdir().expect("staging");
    let error = members
        .stage_all(&[pack], &[0], staging.path(), &cancelled)
        .expect_err("cancelled stage");
    assert_cancelled(&error);
}

#[test]
fn verified_members_cache_archives_and_inspections() {
    let fixture = Fixture::new();
    let path = fixture.package_zip("pack", "zip", b"good");
    let expected = digest(b"good");
    let control = control();
    let mut members = VerifiedMembers::new(&fixture.store);
    let archive = members.archive("pack").expect("archive");
    assert_eq!(archive, Some(path.clone()));
    assert_eq!(members.archive("unknown").expect("unknown"), None);
    assert_eq!(members.archive("later").expect("cached miss"), None);
    fixture.pin_package("later", &file_digest(&path));
    assert_eq!(members.archive("later").expect("still cached miss"), None);
    let mut fresh = VerifiedMembers::new(&fixture.store);
    let archive = fresh.archive("later").expect("fresh lookup");
    assert_eq!(archive, Some(path.clone()));
    crate::archive::reset_hashed_file_count();
    let checked = member("pack", ENTRY, 4, &expected);
    let status = members
        .check(checked, MemberCheck::Metadata, &control)
        .expect("first check");
    assert_eq!(status, MemberStatus::Verified { digest: None });
    assert_eq!(crate::archive::hashed_file_count(), 1);
    let status = members
        .check(checked, MemberCheck::Metadata, &control)
        .expect("second check");
    assert_eq!(status, MemberStatus::Verified { digest: None });
    assert_eq!(crate::archive::hashed_file_count(), 1);
    fs::remove_file(&path).expect("remove cached file");
    let archive = members.archive("pack").expect("cached archive path");
    assert_eq!(archive, Some(path));
}

#[test]
fn profile_switch_plan_refuses_non_installable_and_7z_digest_mismatch() {
    let jar_fixture = Fixture::new();
    let jar = jar_fixture.cached("jar", "jar");
    write_zip(&jar, ENTRY, b"good");
    jar_fixture.pin_package("jar", &file_digest(&jar));
    switch_claim(&jar_fixture, "jar", DESTINATION, ENTRY, 4, &digest(b"good"));
    let error = super::plan_profile_switch(&jar_fixture.store, &jar_fixture.game, "target")
        .expect_err("jar refused");
    assert_eq!(code_of(&error), Some(ErrorCode::ProfileArchiveMissing));
    assert_eq!(
        format!("{error:#}"),
        "PROFILE_ARCHIVE_MISSING: package jar has no verified archive member for addons/mod.plugin; run 'modn cache show' or reacquire the package"
    );
    let missing = BTreeMap::from([("a".to_owned(), vec!["one".to_owned(), "two".to_owned()])]);
    let more = missing_switch_error(&missing);
    assert!(format!("{more:#}").contains("for one and 1 more path(s); run 'modn cache show'"));
    let sevenz_fixture = Fixture::new();
    sevenz_fixture.package_7z("pack", &[("pack/other.plugin", b"drain"), (ENTRY, b"good")]);
    let recorded = digest(b"evil");
    switch_claim(&sevenz_fixture, "pack", DESTINATION, ENTRY, 4, &recorded);
    let error = super::plan_profile_switch(&sevenz_fixture.store, &sevenz_fixture.game, "target")
        .expect_err("digest mismatch refused");
    assert_eq!(code_of(&error), Some(ErrorCode::ProfileArchiveMissing));
    assert!(format!("{error:#}").contains("pack"));
}

#[test]
fn members_of_one_archive_are_read_together() {
    let fixture = Fixture::new();
    let files: [(&str, &[u8]); 3] = [
        ("pack/a.plugin", b"alpha"),
        ("pack/b.plugin", b"beta"),
        ("pack/c.plugin", b"gamma"),
    ];
    fixture.package_7z("solid", &files);
    fixture.package_zip("single", "zip", b"good");
    let control = control();
    let digests = files.map(|(_, bytes)| digest(bytes));
    let good = digest(b"good");
    let mut requested = vec![member("single", ENTRY, 4, &good)];
    for ((entry, bytes), digest) in files.iter().zip(&digests).rev() {
        requested.push(member("solid", entry, bytes.len() as u64, digest));
    }
    let mut members = VerifiedMembers::new(&fixture.store);
    take_archive_reads();
    let statuses = members
        .check_all(&requested, MemberCheck::Digest, &control)
        .expect("check");
    assert_eq!(take_archive_reads(), 2);
    for (status, member) in statuses.iter().zip(&requested) {
        let digest = Some(member.blake3.to_owned());
        assert_eq!(*status, MemberStatus::Verified { digest });
    }
    let staging = tempdir().expect("staging");
    let staged = members
        .stage_all(&requested, &[7, 5, 3, 1], staging.path(), &control)
        .expect("stage");
    assert_eq!(take_archive_reads(), 2);
    for ((path, ordinal), member) in staged.iter().zip([7, 5, 3, 1]).zip(&requested) {
        assert_eq!(*path, staging.path().join(format!("{ordinal}.bin")));
        assert_eq!(file_digest(path), member.blake3);
    }
}

#[test]
fn one_bad_member_does_not_hide_the_status_of_the_others() {
    let fixture = Fixture::new();
    fixture.package_7z("solid", &[("pack/a.plugin", b"alpha"), (ENTRY, b"good")]);
    let (alpha, good, wrong) = (digest(b"alpha"), digest(b"good"), digest(b"evil"));
    let requested = [
        member("solid", "pack/a.plugin", 5, &wrong),
        member("solid", "pack/absent.plugin", 5, &alpha),
        member("solid", ENTRY, 4, &good),
    ];
    let statuses = VerifiedMembers::new(&fixture.store)
        .check_all(&requested, MemberCheck::Digest, &control())
        .expect("check");
    assert_eq!(
        statuses,
        [
            MemberStatus::Unavailable(MemberProblem::DigestMismatch),
            MemberStatus::Unavailable(MemberProblem::MissingEntry),
            MemberStatus::Verified { digest: Some(good) },
        ]
    );
}

#[test]
fn an_entry_that_two_paths_use_is_staged_for_both() {
    let fixture = Fixture::new();
    fixture.package_7z("solid", &[(ENTRY, b"good")]);
    let good = digest(b"good");
    let twice = [member("solid", ENTRY, 4, &good); 2];
    let staging = tempdir().expect("staging");
    let staged = VerifiedMembers::new(&fixture.store)
        .stage_all(&twice, &[0, 1], staging.path(), &control())
        .expect("stage");
    assert_eq!(staged.len(), 2);
    for path in staged {
        assert_eq!(fs::read(path).expect("staged bytes"), b"good");
    }
}
