use super::catalog::CatalogInstall;
use super::catalog_tests::{plan, Fixture};
use super::install::Fault;
use super::{CatalogRelease, NativeInjectorPolicy, NexusProvenance};
use crate::acquisition::NexusFile;
use crate::archive::inspect;
use crate::buckets::PackageSource;
use crate::history::{HistoryContext, StandalonePackage};
use crate::planning::{InstallPlan, PlannedFile};
use crate::transactions::undo::UndoRestore;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use zip::write::SimpleFileOptions;

fn provenance() -> NexusProvenance {
    NexusProvenance::new(
        "cyberpunk2077",
        6945,
        123_456,
        "example-mod.zip",
        Some("Example Mod".to_owned()),
        Some("1.2.3".to_owned()),
    )
    .expect("provenance")
}

fn nexus_source() -> PackageSource {
    PackageSource::Nexus {
        game_domain: "cyberpunk2077".to_owned(),
        mod_id: 6945,
        file_id: 123_456,
        file_name: "example-mod.zip".to_owned(),
    }
}

fn standalone(fixture: &Fixture) -> HistoryContext {
    HistoryContext::new("test-game", fixture.game.clone())
        .with_standalone(StandalonePackage::new("nexusmod", nexus_source()))
}

#[test]
fn nexus_install_commits_provenance_with_ownership_and_listed_package() {
    let mut fixture = Fixture::new();
    let archive = fixture.archive("nexusmod");
    let expected = provenance();
    let game = fixture.game.clone();
    let planned_game = game.clone();
    let package = fixture
        .store
        .install_operations_zip_with_nexus_planned(
            &game,
            &archive,
            &expected,
            &[],
            |_store, path| Ok(plan(&planned_game, path)),
        )
        .expect("nexus install");
    assert_eq!(package.nexus, Some(expected.clone()));
    assert_eq!(package.catalog, None);
    assert_eq!(fixture.count("nexus_provenance"), 1);
    assert_eq!(fixture.count("managed_packages"), 1);
    assert_eq!(fixture.count("managed_files"), 1);
    assert_eq!(fixture.count("catalog_provenance"), 0);

    let row: (
        String,
        String,
        i64,
        i64,
        String,
        Option<String>,
        Option<String>,
    ) = fixture
        .store
        .connection
        .query_row(
            "SELECT package_id, game_domain, mod_id, file_id, file_name, \
                    upstream_name, upstream_version FROM nexus_provenance",
            [],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                ))
            },
        )
        .expect("provenance row");
    assert_eq!(
        row,
        (
            package.id.clone(),
            "cyberpunk2077".to_owned(),
            6945,
            123_456,
            "example-mod.zip".to_owned(),
            Some("Example Mod".to_owned()),
            Some("1.2.3".to_owned()),
        )
    );
    assert_eq!(
        fixture.store.nexus_provenance(&package.id).expect("read"),
        Some(expected.clone())
    );

    let columns: Vec<String> = fixture
        .store
        .connection
        .prepare("PRAGMA table_info(nexus_provenance)")
        .expect("columns")
        .query_map([], |row| row.get(1))
        .expect("column rows")
        .collect::<rusqlite::Result<_>>()
        .expect("column names");
    assert_eq!(
        columns,
        [
            "package_id",
            "game_domain",
            "mod_id",
            "file_id",
            "file_name",
            "upstream_name",
            "upstream_version",
        ]
    );

    let plain_archive = fixture.archive("plain");
    let plain_plan = plan(&game, &plain_archive);
    let plain = fixture
        .store
        .install_operations_zip(&game, &plain_archive, &plain_plan)
        .expect("plain install");
    assert_eq!(plain.nexus, None);

    let listed = fixture.store.installed(&game).expect("installed");
    assert_eq!(listed.len(), 2);
    let nexus_listed = listed
        .iter()
        .find(|package| package.nexus.is_some())
        .expect("nexus package listed");
    assert_eq!(nexus_listed.nexus, Some(expected.clone()));
    let value = serde_json::to_value(nexus_listed).expect("package JSON");
    assert_eq!(value["nexus"]["game_domain"], "cyberpunk2077");
    assert_eq!(value["nexus"]["mod_id"], 6945);
    assert_eq!(value["nexus"]["file_id"], 123_456);
    assert_eq!(value["nexus"]["file_name"], "example-mod.zip");
    assert_eq!(value["nexus"]["upstream_name"], "Example Mod");
    assert_eq!(value["nexus"]["upstream_version"], "1.2.3");
    let plain_value = serde_json::to_value(&plain).expect("plain JSON");
    assert!(plain_value.get("nexus").is_none(), "{plain_value}");

    fixture.uninstall(&package.id).expect("uninstall");
    assert_eq!(fixture.count("nexus_provenance"), 0);
    assert_eq!(fixture.count("managed_packages"), 1);
    assert!(!fixture.game.join("addons/nexusmod.plugin").exists());
}

#[test]
fn a_failed_provenance_insert_rolls_back_the_whole_install() {
    let mut fixture = Fixture::new();
    fixture
        .store
        .connection
        .execute_batch(
            "CREATE TRIGGER fail_nexus_provenance BEFORE INSERT ON nexus_provenance
             BEGIN SELECT RAISE(ABORT, 'injected provenance failure'); END;",
        )
        .expect("trigger");
    let archive = fixture.archive("nexusmod");
    let proposal = plan(&fixture.game, &archive);
    let game = fixture.game.clone();
    let error = fixture
        .store
        .install_operations_zip_with_nexus(&game, &archive, &proposal, &provenance(), &[])
        .expect_err("provenance failure must refuse the install");
    assert!(
        error.to_string().contains("injected provenance failure"),
        "{error:#}"
    );
    assert_eq!(fixture.count("managed_packages"), 0);
    assert_eq!(fixture.count("managed_files"), 0);
    assert_eq!(fixture.count("nexus_provenance"), 0);
    assert_eq!(fixture.count("pending_transactions"), 0);
    assert!(!fixture.game.join("addons/nexusmod.plugin").exists());
}

#[test]
fn a_rolled_back_nexus_install_leaves_no_provenance() {
    let mut fixture = Fixture::new();
    let archive = fixture.archive("nexusmod");
    let proposal = plan(&fixture.game, &archive);
    let game = fixture.game.clone();
    let expected = provenance();
    assert!(fixture
        .store
        .install_locked(
            &game,
            &archive,
            &proposal,
            Some(Fault::FailAfter(1)),
            &[],
            None,
            Some(super::DirectOrigin::Nexus(&expected)),
            NativeInjectorPolicy::Refuse,
            None,
        )
        .is_err());
    assert_eq!(fixture.count("nexus_provenance"), 0);
    assert_eq!(fixture.count("managed_packages"), 0);
    assert!(!fixture.game.join("addons/nexusmod.plugin").exists());
}

#[test]
fn undo_of_a_nexus_install_removes_its_provenance() {
    let mut fixture = Fixture::new();
    let archive = fixture.archive("nexusmod");
    let expected = provenance();
    fixture.store.set_history_context(standalone(&fixture));
    let proposal = plan(&fixture.game, &archive);
    let game = fixture.game.clone();
    let package = fixture
        .store
        .install_operations_zip_with_nexus(&game, &archive, &proposal, &expected, &[])
        .expect("nexus install");
    let operations = fixture.store.history(None).expect("history");
    assert_eq!(operations.len(), 1);
    let target = operations[0].clone();
    assert_eq!(
        target.packages[0]
            .release_after
            .as_ref()
            .expect("after")
            .nexus,
        Some(expected.clone())
    );

    fixture
        .store
        .set_history_context(standalone(&fixture).with_undo_of(target.id.clone()));
    let removed = fixture
        .store
        .uninstall_for_undo(&game, &target)
        .expect("undo install");
    assert_eq!(removed, vec![package.id]);
    assert_eq!(fixture.count("nexus_provenance"), 0);
    assert!(fixture
        .store
        .installed(&game)
        .expect("installed")
        .is_empty());

    let operations = fixture.store.history(None).expect("history");
    assert_eq!(
        operations[0].packages[0]
            .release_before
            .as_ref()
            .expect("before")
            .nexus,
        Some(expected)
    );
}

#[test]
fn undo_of_a_nexus_uninstall_restores_its_provenance() {
    let mut fixture = Fixture::new();
    let archive = fixture.archive("nexusmod");
    let expected = provenance();
    fixture.store.set_history_context(standalone(&fixture));
    let proposal = plan(&fixture.game, &archive);
    let game = fixture.game.clone();
    let package = fixture
        .store
        .install_operations_zip_with_nexus(&game, &archive, &proposal, &expected, &[])
        .expect("nexus install");
    fixture.store.set_history_context(standalone(&fixture));
    fixture.uninstall(&package.id).expect("uninstall");
    assert_eq!(fixture.count("nexus_provenance"), 0);

    let operations = fixture.store.history(None).expect("history");
    let target = operations[0].clone();
    assert_eq!(
        target.packages[0]
            .release_before
            .as_ref()
            .expect("before")
            .nexus,
        Some(expected.clone())
    );
    let expected_files: Vec<_> = target.packages[0]
        .files
        .iter()
        .filter(|file| file.digest_before.is_some())
        .cloned()
        .collect();
    let restore = UndoRestore::new(
        archive.clone(),
        plan(&game, &archive),
        expected_files,
        None,
        Vec::new(),
        NativeInjectorPolicy::Refuse,
    )
    .with_nexus(Some(expected.clone()));
    fixture
        .store
        .set_history_context(standalone(&fixture).with_undo_of(target.id.clone()));
    let installed = fixture
        .store
        .restore_for_undo(&game, &target, &[restore])
        .expect("undo uninstall");
    assert_eq!(installed.len(), 1);
    assert_eq!(installed[0].nexus, Some(expected.clone()));
    assert_eq!(fixture.count("nexus_provenance"), 1);
    assert_eq!(
        fixture.store.installed(&game).expect("installed")[0].nexus,
        Some(expected.clone())
    );

    let operations = fixture.store.history(None).expect("history");
    assert_eq!(
        operations[0].packages[0]
            .release_after
            .as_ref()
            .expect("after")
            .nexus,
        Some(expected)
    );
}

#[test]
fn uninstall_snapshot_carries_nexus_without_install_history() {
    let mut fixture = Fixture::new();
    let archive = fixture.archive("nexusmod");
    let expected = provenance();
    let proposal = plan(&fixture.game, &archive);
    let game = fixture.game.clone();
    let package = fixture
        .store
        .install_operations_zip_with_nexus(&game, &archive, &proposal, &expected, &[])
        .expect("nexus install without history");
    fixture.store.set_history_context(standalone(&fixture));
    fixture.uninstall(&package.id).expect("uninstall");
    let operations = fixture.store.history(None).expect("history");
    assert_eq!(
        operations[0].packages[0]
            .release_before
            .as_ref()
            .expect("before")
            .nexus,
        Some(expected)
    );
}

#[test]
fn invalid_nexus_provenance_and_catalog_overlap_are_refused() {
    assert!(NexusProvenance::new("Bad Domain", 1, 1, "mod.zip", None, None).is_err());
    assert!(NexusProvenance::new("cyberpunk2077", 0, 1, "mod.zip", None, None).is_err());
    assert!(NexusProvenance::new("cyberpunk2077", 1, 0, "mod.zip", None, None).is_err());
    assert!(NexusProvenance::new("cyberpunk2077", 1, 1, "dir/mod.zip", None, None).is_err());
    assert!(
        NexusProvenance::new("cyberpunk2077", 1, 1, "mod.zip", Some(String::new()), None).is_err()
    );

    let file = NexusFile::new("cyberpunk2077", 6945, 123_456, "example-mod.zip").expect("file");
    let from_file = NexusProvenance::from_file(&file, None, None).expect("provenance from file");
    assert_eq!(from_file.game_domain, "cyberpunk2077");
    assert_eq!(from_file.mod_id, 6945);
    assert_eq!(from_file.file_id, 123_456);
    assert_eq!(from_file.file_name, "example-mod.zip");
    assert_eq!(from_file.upstream_name, None);

    let mut fixture = Fixture::new();
    let archive = fixture.archive("nexusmod");
    let proposal = plan(&fixture.game, &archive);
    let game = fixture.game.clone();
    let release = CatalogRelease::new(
        super::CatalogReference {
            bucket: "deps".to_owned(),
            game_id: "test-game".to_owned(),
            mod_id: "nexusmod".to_owned(),
        },
        Vec::new(),
    );
    let expected = provenance();
    assert!(fixture
        .store
        .install_locked(
            &game,
            &archive,
            &proposal,
            None,
            &[],
            Some(CatalogInstall {
                release: &release,
                replacing: None,
            }),
            Some(super::DirectOrigin::Nexus(&expected)),
            NativeInjectorPolicy::Refuse,
            None,
        )
        .is_err());
    assert_eq!(fixture.count("nexus_provenance"), 0);
    assert_eq!(fixture.count("managed_packages"), 0);
    assert_eq!(fixture.count("catalog_provenance"), 0);
}

#[test]
fn nexus_install_accepts_an_approved_tool_executable() {
    let mut fixture = Fixture::new();
    let archive = tool_archive(&fixture);
    let game = fixture.game.clone();
    let expected = provenance();
    let proposal = tool_plan(&game, &archive);

    assert!(fixture
        .store
        .install_operations_zip_with_nexus(&game, &archive, &proposal, &expected, &[])
        .is_err());
    assert_eq!(fixture.count("nexus_provenance"), 0);
    assert!(!fixture.game.join("tools/helper.exe").exists());

    let approved = vec!["tools/helper.exe".to_owned()];
    let package = fixture
        .store
        .install_operations_zip_with_nexus(&game, &archive, &proposal, &expected, &approved)
        .expect("approved tool install");
    assert_eq!(package.nexus, Some(expected));
    assert!(fixture.game.join("tools/helper.exe").is_file());
    assert_eq!(fixture.count("nexus_provenance"), 1);
}

fn tool_archive(fixture: &Fixture) -> PathBuf {
    let path = fixture
        .game
        .parent()
        .expect("fixture parent")
        .join("tool.zip");
    let mut zip = zip::ZipWriter::new(File::create(&path).expect("archive"));
    zip.start_file("tools/helper.exe", SimpleFileOptions::default())
        .expect("entry");
    zip.write_all(b"synthetic tool").expect("payload");
    zip.finish().expect("finish");
    path
}

fn tool_plan(game: &std::path::Path, archive: &std::path::Path) -> InstallPlan {
    let checked = inspect(archive).expect("inspect");
    InstallPlan {
        archive_blake3: checked.blake3,
        game_installation: game.to_path_buf(),
        status: crate::planning::PlanStatus::Reviewable,
        metadata_only: true,
        operations: vec![PlannedFile {
            root: "game".to_owned(),
            destination: "tools/helper.exe".to_owned(),
            source: "tools/helper.exe".to_owned(),
            bytes: checked.files[0].bytes,
            kind: "file-copy".to_owned(),
            owned_directory: None,
        }],
        blockers: Vec::new(),
        skipped_generated_files: Vec::new(),
        kept_settings: Vec::new(),
        settings_folders: Vec::new(),
        content_base: None,
        content_root: None,
        overrides: Vec::new(),
    }
}
