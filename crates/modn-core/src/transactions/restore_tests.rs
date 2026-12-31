use super::install::Fault;
use super::journal::lock_store;
use super::restore::RestoreCandidate;
use super::verified_members::VerifiedMembers;
use super::withdrawal::{RemovalCommit, WithdrawalKind};
use super::ManagedPackage;
use crate::archive::inspect;
use crate::error::{code_of, ErrorCode};
use crate::planning::{InstallPlan, PlanStatus, PlannedFile};
use crate::state::Store;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use tempfile::{tempdir, TempDir};
use zip::write::SimpleFileOptions;

pub(super) const SHARED: &str = "addons/shared.plugin";
pub(super) const UNMANAGED: &str = "addons/user-notes.txt";
pub(super) const ENTRY: &str = "pack/shared.plugin";

pub(super) struct Fixture {
    _dir: TempDir,
    pub(super) store: Store,
    pub(super) game: PathBuf,
}

impl Fixture {
    pub(super) fn new() -> Self {
        let dir = tempdir().expect("fixture");
        let game = dir.path().join("game");
        fs::create_dir_all(game.join("bin")).expect("bin");
        fs::write(game.join("bin/TestGame.exe"), b"game-exe").expect("exe");
        fs::create_dir_all(game.join("addons")).expect("addons");
        fs::write(game.join(UNMANAGED), b"user-bytes").expect("unmanaged");
        let game = game.canonicalize().expect("canonical game");
        let store = Store::open(&dir.path().join("state/state.sqlite")).expect("state");
        Self {
            _dir: dir,
            store,
            game,
        }
    }

    pub(super) fn archive(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self._dir.path().join(format!("{name}.zip"));
        let mut zip = zip::ZipWriter::new(File::create(&path).expect("zip"));
        zip.start_file(ENTRY, SimpleFileOptions::default())
            .expect("entry");
        zip.write_all(bytes).expect("bytes");
        zip.finish().expect("finish");
        path
    }

    pub(super) fn plan(&self, archive: &Path, destination: &str) -> InstallPlan {
        let checked = inspect(archive).expect("inspect");
        InstallPlan {
            archive_blake3: checked.blake3,
            game_installation: self.game.clone(),
            status: PlanStatus::Reviewable,
            metadata_only: true,
            operations: checked
                .files
                .into_iter()
                .map(|entry| PlannedFile {
                    source: entry.entry,
                    destination: destination.to_owned(),
                    bytes: entry.bytes,
                    kind: "file-copy".into(),
                    owned_directory: None,
                    root: "game".into(),
                })
                .collect(),
            blockers: Vec::new(),
            skipped_generated_files: Vec::new(),
            kept_settings: Vec::new(),
            settings_folders: Vec::new(),
            content_base: None,
            content_root: None,
            overrides: Vec::new(),
        }
    }

    pub(super) fn install(&mut self, name: &str, bytes: &[u8]) -> ManagedPackage {
        let archive = self.archive(name, bytes);
        let plan = self.plan(&archive, SHARED);
        let game = self.game.clone();
        let package = self
            .store
            .install_operations_zip_with_permissions(&game, &archive, &plan, &[])
            .expect("install");
        self.seed_cache(name, &archive);
        package
    }

    fn seed_cache(&self, name: &str, archive: &Path) {
        let cache = self.cache_root();
        fs::remove_file(self.index_path()).expect("index of the kept copy");
        for entry in fs::read_dir(&cache).expect("cache") {
            let path = entry.expect("entry").path();
            if path.to_string_lossy().contains("#local-v1-") {
                fs::remove_file(path).expect("kept copy");
            }
        }
        fs::copy(archive, self.cached_archive(name)).expect("cache entry");
    }

    pub(super) fn cache_root(&self) -> PathBuf {
        self.store.state_root.join("cache")
    }

    fn cached_archive(&self, name: &str) -> PathBuf {
        self.cache_root()
            .join(format!("test-game#{name}#1.0#0000000.zip"))
    }

    fn index_path(&self) -> PathBuf {
        self.cache_root().join(".digest-index.json")
    }

    fn archive_pin(&self, name: &str) -> String {
        blake3::hash(&fs::read(self.cached_archive(name)).expect("archive bytes"))
            .to_hex()
            .to_string()
    }

    fn write_index(&self, pin: &str, entry_name: &str) {
        fs::write(
            self.index_path(),
            format!(r#"{{"version":1,"entries":{{"blake3:{pin}":"{entry_name}"}}}}"#),
        )
        .expect("index");
    }

    fn uninstall(&mut self, package_id: &str) -> anyhow::Result<()> {
        let game = self.game.clone();
        self.store.uninstall(&game, package_id)
    }

    pub(super) fn path(&self) -> PathBuf {
        self.game.join(SHARED)
    }

    pub(super) fn bytes(&self) -> Vec<u8> {
        fs::read(self.path()).expect("bytes")
    }

    pub(super) fn winner(&self) -> Option<String> {
        self.store
            .connection
            .query_row(
                "SELECT package_id FROM managed_files WHERE relative_path=?1",
                [SHARED],
                |row| row.get(0),
            )
            .ok()
    }

    fn count(&self, sql: &str) -> i64 {
        self.store
            .connection
            .query_row(sql, [], |row| row.get(0))
            .expect("count")
    }

    pub(super) fn installed(&self) -> usize {
        self.store.installed(&self.game).expect("installed").len()
    }

    pub(super) fn pending(&self) -> usize {
        self.store.pending().expect("pending").len()
    }

    pub(super) fn crash_uninstall(&mut self, package_id: &str) -> String {
        let _guard = lock_store(&self.store).expect("lock");
        let mut commit = RemovalCommit::default();
        let result = self.store.uninstall_kind_locked(
            &self.game,
            package_id,
            WithdrawalKind::StandaloneUninstall,
            Some(Fault::CrashAfter(1)),
            &mut commit,
        );
        assert!(result.is_err(), "the injected stop must fail");
        let pending = self.store.pending().expect("pending");
        assert_eq!(pending.len(), 1);
        pending[0].id.clone()
    }

    fn unmanaged_intact(&self) {
        assert_eq!(
            fs::read(self.game.join(UNMANAGED)).expect("unmanaged"),
            b"user-bytes"
        );
    }
}

#[test]
fn restore_uninstall_winner_uses_next_claimant_bytes() {
    let mut fixture = Fixture::new();
    let first = fixture.install("first", b"first-bytes");
    let second = fixture.install("second", b"second-bytes");
    assert_eq!(fixture.bytes(), b"second-bytes");

    fixture.uninstall(&second.id).expect("uninstall winner");

    assert_eq!(fixture.bytes(), b"first-bytes");
    assert_eq!(fixture.winner(), Some(first.id.clone()));
    assert_eq!(fixture.count("SELECT COUNT(*) FROM file_claims"), 1);
    assert_eq!(fixture.installed(), 1);
    assert_eq!(fixture.count("SELECT COUNT(*) FROM profile_packages"), 1);
    assert_eq!(fixture.pending(), 0);
    fixture.unmanaged_intact();
}

#[test]
fn restore_chain_uses_priority_order() {
    let mut fixture = Fixture::new();
    let first = fixture.install("first", b"first-bytes");
    let second = fixture.install("second", b"second-bytes");
    let third = fixture.install("third", b"third-bytes");

    fixture.uninstall(&third.id).expect("uninstall third");
    assert_eq!(fixture.bytes(), b"second-bytes");
    assert_eq!(fixture.winner(), Some(second.id.clone()));

    fixture.uninstall(&second.id).expect("uninstall second");
    assert_eq!(fixture.bytes(), b"first-bytes");
    assert_eq!(fixture.winner(), Some(first.id.clone()));
    assert_eq!(fixture.installed(), 1);
}

#[test]
fn restore_skips_a_disabled_claimant() {
    let mut fixture = Fixture::new();
    let first = fixture.install("first", b"first-bytes");
    let second = fixture.install("second", b"second-bytes");
    let third = fixture.install("third", b"third-bytes");
    fixture
        .store
        .profile_toggle(&fixture.game, "default", &second.id, false)
        .expect("disable second");

    fixture.uninstall(&third.id).expect("uninstall third");
    assert_eq!(fixture.bytes(), b"first-bytes");
    assert_eq!(fixture.winner(), Some(first.id.clone()));
}

#[test]
fn restore_missing_archive_refuses_without_change() {
    let mut fixture = Fixture::new();
    fixture.install("first", b"first-bytes");
    let second = fixture.install("second", b"second-bytes");
    fs::remove_dir_all(fixture.store.state_root.join("cache")).expect("remove cache");

    let error = fixture.uninstall(&second.id).expect_err("refuse");
    assert_eq!(code_of(&error), Some(ErrorCode::ProfileArchiveMissing));
    let message = format!("{error:#}");
    assert!(message.starts_with("PROFILE_ARCHIVE_MISSING:"), "{message}");
    assert!(message.contains("modn cache show"), "{message}");
    assert_eq!(fixture.bytes(), b"second-bytes");
    assert_eq!(fixture.winner(), Some(second.id.clone()));
    assert_eq!(fixture.installed(), 2);
    assert_eq!(fixture.count("SELECT COUNT(*) FROM file_claims"), 2);
    assert_eq!(fixture.pending(), 0);
}

#[test]
fn restore_archive_entry_mismatch_refuses_without_change() {
    let mut fixture = Fixture::new();
    fixture.install("first", b"first-bytes");
    let second = fixture.install("second", b"second-bytes");
    fixture
        .store
        .connection
        .execute(
            "UPDATE file_claims SET blake3=?1 WHERE relative_path=?2 AND package_id<>?3",
            rusqlite::params![digest_bytes(b"wrong"), SHARED, second.id],
        )
        .expect("tamper claim");

    let error = fixture.uninstall(&second.id).expect_err("refuse");
    assert_eq!(code_of(&error), Some(ErrorCode::ProfileArchiveMissing));
    let message = format!("{error:#}");
    assert!(message.contains("archive entry"), "{message}");
    assert_eq!(fixture.bytes(), b"second-bytes");
    assert_eq!(fixture.winner(), Some(second.id.clone()));
    assert_eq!(fixture.pending(), 0);
}

#[test]
fn restore_drifted_winner_refuses_with_profile_drift() {
    let mut fixture = Fixture::new();
    fixture.install("first", b"first-bytes");
    let second = fixture.install("second", b"second-bytes");
    fs::write(fixture.path(), b"user-edit").expect("edit");

    let error = fixture.uninstall(&second.id).expect_err("refuse");
    assert_eq!(code_of(&error), Some(ErrorCode::ProfileDrift));
    let message = format!("{error:#}");
    assert!(message.starts_with("PROFILE_DRIFT:"), "{message}");
    assert!(message.contains("modn doctor"), "{message}");
    assert_eq!(fixture.bytes(), b"user-edit");
    assert_eq!(fixture.installed(), 2);
    assert_eq!(fixture.pending(), 0);
}

#[test]
fn restore_leaves_unmanaged_files_untouched() {
    let mut fixture = Fixture::new();
    fixture.install("first", b"first-bytes");
    let second = fixture.install("second", b"second-bytes");

    fixture.uninstall(&second.id).expect("uninstall winner");
    fixture.unmanaged_intact();
    assert_eq!(fixture.bytes(), b"first-bytes");
}

#[test]
fn restore_without_claimant_removes_the_path() {
    let mut fixture = Fixture::new();
    let only = fixture.install("only", b"only-bytes");

    fixture.uninstall(&only.id).expect("uninstall");
    assert!(!fixture.path().exists());
    assert_eq!(fixture.count("SELECT COUNT(*) FROM managed_files"), 0);
    fixture.unmanaged_intact();
}

#[test]
fn restore_shadowed_only_uninstall_keeps_winner_bytes() {
    let mut fixture = Fixture::new();
    let first = fixture.install("first", b"first-bytes");
    let second = fixture.install("second", b"second-bytes");

    fixture.uninstall(&first.id).expect("uninstall shadowed");
    assert_eq!(fixture.bytes(), b"second-bytes");
    assert_eq!(fixture.winner(), Some(second.id.clone()));
    assert_eq!(fixture.installed(), 1);
}

fn candidate(package_id: &str) -> RestoreCandidate {
    RestoreCandidate {
        package_id: package_id.to_owned(),
        destination: SHARED.to_owned(),
        archive_entry: ENTRY.to_owned(),
        blake3: String::new(),
        bytes: 0,
    }
}

#[test]
fn restore_uses_a_verified_index_hint_without_rewriting_the_index() {
    let mut fixture = Fixture::new();
    let first = fixture.install("first", b"first-bytes");
    let keyed = fixture.cached_archive("first");
    let hinted = fixture.cache_root().join("test-game#first#1.0#0000001.zip");
    fs::copy(&keyed, &hinted).expect("second valid entry");
    let pin = fixture.archive_pin("first");
    let hinted_name = hinted.file_name().expect("entry name").to_string_lossy();
    fixture.write_index(&pin, &hinted_name);
    let index = fs::read(fixture.index_path()).expect("index");

    let archive = VerifiedMembers::new(&fixture.store)
        .archive(&candidate(&first.id).package_id)
        .expect("lookup")
        .expect("verified archive");

    assert_eq!(
        archive, hinted,
        "the verified index hint chooses among matching entries"
    );
    assert_eq!(fs::read(fixture.index_path()).expect("index"), index);
}

#[test]
fn restore_refuses_tampered_or_stale_indexed_archives_without_rewriting_index() {
    for stale in [false, true] {
        let mut fixture = Fixture::new();
        fixture.install("first", b"first-bytes");
        let second = fixture.install("second", b"second-bytes");
        let cached = fixture.cached_archive("first");
        let pin = fixture.archive_pin("first");
        let recorded = if stale {
            fs::remove_file(&cached).expect("remove archive");
            "test-game#first#1.0#0000001.zip"
        } else {
            fs::write(&cached, b"tampered").expect("tamper archive");
            "test-game#first#1.0#0000000.zip"
        };
        fixture.write_index(&pin, recorded);
        let index = fs::read(fixture.index_path()).expect("index");

        let error = fixture
            .uninstall(&second.id)
            .expect_err("refuse an unverifiable indexed archive");

        assert_eq!(code_of(&error), Some(ErrorCode::ProfileArchiveMissing));
        assert_eq!(fixture.bytes(), b"second-bytes");
        assert_eq!(fixture.winner(), Some(second.id.clone()));
        assert_eq!(
            fs::read(fixture.index_path()).expect("index"),
            index,
            "a read-only lookup keeps the stale record"
        );
        if !stale {
            assert_eq!(fs::read(&cached).expect("cached"), b"tampered");
        }
    }
}

#[test]
fn restore_scans_when_the_index_is_missing_corrupt_or_a_miss() {
    let cases: [Option<&[u8]>; 3] = [
        None,
        Some(b"corrupt index"),
        Some(br#"{"version":1,"entries":{}}"#),
    ];
    for payload in cases {
        let mut fixture = Fixture::new();
        fixture.install("first", b"first-bytes");
        let second = fixture.install("second", b"second-bytes");
        if let Some(payload) = payload {
            fs::write(fixture.index_path(), payload).expect("index");
        }

        fixture.uninstall(&second.id).expect("restore from scan");

        assert_eq!(fixture.bytes(), b"first-bytes");
        match payload {
            Some(payload) => assert_eq!(
                fs::read(fixture.index_path()).expect("index").as_slice(),
                payload,
                "a read-only lookup keeps the index bytes"
            ),
            None => assert!(
                !fixture.index_path().exists(),
                "a read-only lookup must not create the index"
            ),
        }
    }
}

fn digest_bytes(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

#[test]
fn restore_undo_of_install_refuses_a_winning_package() {
    let mut fixture = Fixture::new();
    fixture.install("first", b"first-bytes");
    let second = fixture.install("second", b"second-bytes");
    let allowed = std::collections::BTreeSet::from([second.id.clone()]);
    let _guard = lock_store(&fixture.store).expect("lock");
    let mut commit = RemovalCommit::default();

    let error = fixture
        .store
        .withdraw_member_locked(&fixture.game, &second.id, &allowed, &mut commit)
        .expect_err("refuse undo");
    let message = format!("{error:#}");
    assert!(message.contains("CONFLICT"), "{message}");
    assert!(
        message.contains("cannot restore the next claimant"),
        "{message}"
    );
    assert_eq!(fixture.bytes(), b"second-bytes");
    assert_eq!(fixture.winner(), Some(second.id.clone()));
    assert_eq!(fixture.installed(), 2);
}
