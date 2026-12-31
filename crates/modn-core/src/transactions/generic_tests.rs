use crate::archive::inspect;
use crate::planning::{InstallPlan, PlanIssue, PlannedFile};
use crate::state::Store;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use tempfile::{tempdir, TempDir};
use zip::write::SimpleFileOptions;

mod directories;

fn fixture() -> (TempDir, Store, PathBuf, PathBuf) {
    let dir = tempdir().unwrap();
    let game = dir.path().join("other-game");
    fs::create_dir(&game).unwrap();
    let store = Store::open(&dir.path().join("state/state.sqlite")).unwrap();
    let archive = dir.path().join("package.zip");
    make_zip(&archive, &[("pack/a.bin", b"one"), ("pack/b.bin", b"two")]);
    (dir, store, game, archive)
}
pub(super) fn make_zip(path: &Path, entries: &[(&str, &[u8])]) {
    let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
    for (name, bytes) in entries {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
}
pub(super) fn plan(game: &Path, archive: &Path) -> InstallPlan {
    let checked = inspect(archive).unwrap();
    InstallPlan {
        archive_blake3: checked.blake3,
        game_installation: game.canonicalize().unwrap(),
        status: crate::planning::PlanStatus::Reviewable,
        metadata_only: true,
        operations: checked
            .files
            .into_iter()
            .map(|entry| PlannedFile {
                root: "game".into(),
                destination: format!("data/mods/{}", entry.entry.rsplit('/').next().unwrap()),
                source: entry.entry,
                bytes: entry.bytes,
                kind: "file-copy".into(),
                owned_directory: None,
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
#[test]
fn non_cyberpunk_root_install_list_uninstall_and_recover() {
    let (_dir, mut store, game, archive) = fixture();
    let package = store
        .install_operations_zip(&game, &archive, &plan(&game, &archive))
        .unwrap();
    assert_eq!(package.files.len(), 2);
    assert_eq!(fs::read(game.join("data/mods/a.bin")).unwrap(), b"one");
    assert_eq!(store.installed(&game).unwrap().len(), 1);
    store.uninstall(&game, &package.id).unwrap();
    assert_eq!(store.recover().unwrap(), 0);
    assert!(!game.join("data/mods/a.bin").exists());
}
#[test]
fn single_component_destination_installs_and_uninstalls() {
    let (dir, mut store, game, archive) = fixture();
    let mut proposal = plan(&game, &archive);
    proposal.operations[0].destination = "a.lua".into();
    proposal.operations[1].destination = "Mods/b.lua".into();
    let package = store
        .install_operations_zip(&game, &archive, &proposal)
        .unwrap();
    assert_eq!(fs::read(game.join("a.lua")).unwrap(), b"one");
    assert_eq!(fs::read(game.join("Mods/b.lua")).unwrap(), b"two");
    let second = dir.path().join("second.zip");
    make_zip(
        &second,
        &[("pack/a.bin", b"other"), ("pack/b.bin", b"second")],
    );
    let mut collision = plan(&game, &second);
    collision.operations[0].destination = "a.lua".into();
    let overlap = store
        .install_operations_zip(&game, &second, &collision)
        .unwrap();
    assert_eq!(fs::read(game.join("a.lua")).unwrap(), b"other");
    assert_eq!(store.installed(&game).unwrap().len(), 2);
    store.uninstall(&game, &package.id).unwrap();
    store.uninstall(&game, &overlap.id).unwrap();
    #[cfg(windows)]
    {
        collision.operations[0].destination = "A.LUA".into();
        let case_overlap = store
            .install_operations_zip(&game, &second, &collision)
            .unwrap();
        assert_eq!(fs::read(game.join("A.LUA")).unwrap(), b"other");
        store.uninstall(&game, &case_overlap.id).unwrap();
    }
    assert_eq!(store.recover().unwrap(), 0);
    assert_eq!(fs::read_dir(&game).unwrap().count(), 0);
}
#[test]
fn unsafe_single_component_destinations_are_refused_without_writes() {
    let (_dir, mut store, game, archive) = fixture();
    for destination in [
        "",
        ".",
        "..",
        "/a.lua",
        "a.lua/",
        "C:a.lua",
        "C:",
        "\\\\server\\share\\a.lua",
        "a\\b.lua",
        "a.lua:stream",
        "a.lua.",
        "a.lua ",
        "CON",
        "nul.lua",
        "COM1",
        "lpt9.lua",
        "COM\u{b9}",
        "a*b.lua",
        "install.exe",
    ] {
        let mut proposal = plan(&game, &archive);
        proposal.operations[0].destination = destination.into();
        assert!(
            store
                .install_operations_zip(&game, &archive, &proposal)
                .is_err(),
            "{destination:?}"
        );
        assert_eq!(fs::read_dir(&game).unwrap().count(), 0, "{destination:?}");
        assert!(store.pending().unwrap().is_empty());
    }
}
#[test]
fn independently_rejects_forged_plans_without_writes_or_journals() {
    let (dir, mut store, game, archive) = fixture();
    for choice in 0..11 {
        let mut proposal = plan(&game, &archive);
        match choice {
            0 => proposal.status = crate::planning::PlanStatus::Blocked,
            1 => proposal.blockers.push(PlanIssue {
                code: "BLOCK".into(),
                message: "blocked".into(),
                executable: None,
            }),
            2 => proposal.archive_blake3 = "stale".into(),
            3 => proposal.game_installation = dir.path().to_path_buf(),
            4 => proposal.operations[0].source = "missing/file.bin".into(),
            5 => proposal.operations[0].bytes += 1,
            6 => proposal.operations[0].destination = "../escape/a".into(),
            7 => proposal.operations[0].destination = "data/mods/install.exe".into(),
            8 => proposal.operations[1].destination = proposal.operations[0].destination.clone(),
            9 => proposal.operations[0].kind = "".into(),
            10 => proposal.operations[0].destination = "data/mods".into(),
            _ => unreachable!(),
        }
        assert!(
            store
                .install_operations_zip(&game, &archive, &proposal)
                .is_err(),
            "{choice}"
        );
        assert!(!game.join("data").exists(), "{choice}");
        assert!(store.pending().unwrap().is_empty());
    }
}
#[test]
fn rejects_live_conflicts_archive_changes_and_executable_sources() {
    let (_dir, mut store, game, archive) = fixture();
    let proposal = plan(&game, &archive);
    fs::create_dir_all(game.join("data/mods")).unwrap();
    fs::write(game.join("data/mods/a.bin"), b"unmanaged").unwrap();
    assert!(store
        .install_operations_zip(&game, &archive, &proposal)
        .is_err());
    assert_eq!(
        fs::read(game.join("data/mods/a.bin")).unwrap(),
        b"unmanaged"
    );
    fs::remove_file(game.join("data/mods/a.bin")).unwrap();
    make_zip(
        &archive,
        &[("pack/a.bin", b"changed"), ("pack/b.bin", b"two")],
    );
    assert!(store
        .install_operations_zip(&game, &archive, &proposal)
        .is_err());
    make_zip(
        &archive,
        &[("pack/tool.exe", b"exe"), ("pack/b.bin", b"two")],
    );
    let mut suspicious = plan(&game, &archive);
    suspicious.operations.remove(0);
    assert!(store
        .install_operations_zip(&game, &archive, &suspicious)
        .is_err());
    assert!(store.pending().unwrap().is_empty());
}
#[test]
fn injected_failure_rolls_back_generic_operations() {
    let (_dir, mut store, game, archive) = fixture();
    let proposal = plan(&game, &archive);
    assert!(store
        .install_operations_inner(&game, &archive, &proposal, Some(1))
        .is_err());
    assert!(!game.join("data/mods/a.bin").exists());
    assert!(!game.join("data/mods/b.bin").exists());
    assert!(store.installed(&game).unwrap().is_empty());
    assert_eq!(store.recover().unwrap(), 0);
    assert!(store
        .install_operations_zip(&game, &archive, &proposal)
        .is_ok());
}
#[cfg(windows)]
#[test]
fn junction_path_does_not_escape_generic_root() {
    let (dir, mut store, game, archive) = fixture();
    let outside = dir.path().join("outside");
    fs::create_dir(&outside).unwrap();
    let link = game.join("data");
    let result = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&link)
        .arg(&outside)
        .output()
        .unwrap();
    assert!(result.status.success());
    assert!(store
        .install_operations_zip(&game, &archive, &plan(&game, &archive))
        .is_err());
    assert!(!outside.join("mods/a.bin").exists());
    assert!(store.pending().unwrap().is_empty());
}

#[test]
fn missing_managed_targets_remain_reserved_and_block_reinstallation() {
    let (_dir, mut store, game, archive) = fixture();
    let proposal = plan(&game, &archive);
    let package = store
        .install_operations_zip(&game, &archive, &proposal)
        .unwrap();
    for owned in &package.files {
        fs::remove_file(game.join(&owned.destination)).unwrap();
    }
    assert!(store
        .install_operations_zip(&game, &archive, &proposal)
        .is_err());
    assert!(store.pending().unwrap().is_empty());
    assert_eq!(store.installed(&game).unwrap().len(), 1);
    assert!(!game.join("data/mods/a.bin").exists());
}

#[test]
fn pending_journal_blocks_new_generic_transaction_until_recovery() {
    let (_dir, mut store, game, archive) = fixture();
    store
        .insert_journal(
            "pending-test",
            crate::transactions::journal::JournalAction::Install,
            &game,
            "pending-test",
            None,
            &[],
            &[],
        )
        .unwrap();
    assert!(store
        .install_operations_zip(&game, &archive, &plan(&game, &archive))
        .is_err());
    assert_eq!(store.pending().unwrap().len(), 1);
    assert_eq!(store.recover().unwrap(), 1);
    assert!(store
        .install_operations_zip(&game, &archive, &plan(&game, &archive))
        .is_ok());
}

#[test]
fn generic_executor_refuses_jar_instead_of_zip() {
    let (dir, mut store, game, archive) = fixture();
    let jar = dir.path().join("package.jar");
    fs::copy(&archive, &jar).unwrap();
    assert!(store
        .install_operations_zip(&game, &jar, &plan(&game, &jar))
        .is_err());
    assert!(store.installed(&game).unwrap().is_empty());
}

#[test]
fn nested_root_cannot_take_ownership_of_missing_managed_files() {
    let (_dir, mut store, game, archive) = fixture();
    let original = plan(&game, &archive);
    let owned = store
        .install_operations_zip(&game, &archive, &original)
        .unwrap();
    let nested = game.join("data");
    for file in &owned.files {
        fs::remove_file(game.join(&file.destination)).unwrap();
    }
    let mut request = plan(&nested, &archive);
    for operation in &mut request.operations {
        operation.destination = operation.destination.strip_prefix("data/").unwrap().into();
    }
    assert!(store
        .install_operations_zip(&nested, &archive, &request)
        .is_err());
    assert!(store.pending().unwrap().is_empty());
    assert!(store.installed(&nested).unwrap().is_empty());
    assert_eq!(store.installed(&game).unwrap().len(), 1);
    assert!(!game.join("data/mods/a.bin").exists());
}

#[test]
fn parent_root_cannot_take_ownership_of_nested_managed_installation() {
    let (_dir, mut store, game, archive) = fixture();
    let nested = game.join("data");
    fs::create_dir(&nested).unwrap();
    let mut nested_plan = plan(&nested, &archive);
    for operation in &mut nested_plan.operations {
        operation.destination = operation.destination.strip_prefix("data/").unwrap().into();
    }
    let owned = store
        .install_operations_zip(&nested, &archive, &nested_plan)
        .unwrap();
    for file in &owned.files {
        fs::remove_file(nested.join(&file.destination)).unwrap();
    }
    let parent_plan = plan(&game, &archive);
    assert!(store
        .install_operations_zip(&game, &archive, &parent_plan)
        .is_err());
    assert!(store.pending().unwrap().is_empty());
    assert_eq!(store.installed(&nested).unwrap().len(), 1);
    assert!(store.installed(&game).unwrap().is_empty());
}

#[cfg(windows)]
#[test]
fn short_directory_alias_cannot_reclaim_missing_owned_files() {
    let (_dir, mut store, game, archive) = fixture();
    let long = game.join("r6/scripts/LongDirectoryName");
    fs::create_dir_all(&long).unwrap();
    let command = format!("for %I in ({}) do @echo %~sI", long.display());
    let response = std::process::Command::new("cmd")
        .args(["/C", &command])
        .output()
        .unwrap();
    assert!(response.status.success());
    let short_path = String::from_utf8_lossy(&response.stdout).trim().to_owned();
    let short = Path::new(&short_path)
        .file_name()
        .unwrap()
        .to_string_lossy();
    if short.eq_ignore_ascii_case("LongDirectoryName") {
        eprintln!(
            "NTFS 8.3 aliases unavailable for new test directories; skipping integration path"
        );
        return;
    }
    assert!(
        Path::new(&short_path).exists(),
        "short path: {short_path:?}"
    );
    assert_eq!(
        Path::new(&short_path).canonicalize().unwrap(),
        long.canonicalize().unwrap()
    );

    let mut first = plan(&game, &archive);
    for operation in &mut first.operations {
        let name = operation.destination.rsplit('/').next().unwrap();
        operation.destination = format!("r6/scripts/LongDirectoryName/{name}");
    }
    let owned = store
        .install_operations_zip(&game, &archive, &first)
        .unwrap();
    for file in &owned.files {
        fs::remove_file(game.join(&file.destination)).unwrap();
    }

    let mut alias = plan(&game, &archive);
    for operation in &mut alias.operations {
        let name = operation.destination.rsplit('/').next().unwrap();
        operation.destination = format!("r6/scripts/{short}/{name}");
    }
    let error = store
        .install_operations_zip(&game, &archive, &alias)
        .unwrap_err();
    assert!(
        format!("{error:#}").contains("ALIASED_DESTINATION"),
        "{error:#}"
    );
    assert!(store.pending().unwrap().is_empty());
    assert_eq!(store.installed(&game).unwrap().len(), 1);
    assert!(store.installed(&game).unwrap()[0].id == owned.id);
    for file in &owned.files {
        assert!(!game.join(&file.destination).exists());
    }
}

#[cfg(windows)]
#[test]
fn existing_unicode_case_variant_directory_remains_installable() {
    let (_dir, mut store, game, archive) = fixture();
    let actual = game.join("r6/scripts/\u{00C9}cole");
    fs::create_dir_all(&actual).unwrap();
    let alternate = game.join("r6/scripts/\u{00E9}cole");
    assert_eq!(
        actual.canonicalize().unwrap(),
        alternate.canonicalize().unwrap()
    );

    let mut proposal = plan(&game, &archive);
    for operation in &mut proposal.operations {
        let name = operation.destination.rsplit('/').next().unwrap();
        operation.destination = format!("r6/scripts/\u{00E9}cole/{name}");
    }
    let owned = store
        .install_operations_zip(&game, &archive, &proposal)
        .unwrap();
    assert_eq!(fs::read(actual.join("a.bin")).unwrap(), b"one");
    assert_eq!(fs::read(alternate.join("b.bin")).unwrap(), b"two");
    store.uninstall(&game, &owned.id).unwrap();
    assert!(!actual.join("a.bin").exists());
    assert!(!actual.join("b.bin").exists());
}

#[test]
fn forged_compiler_kind_cannot_bypass_default_executable_denial() {
    let (_temp, mut store, game, archive) = fixture();
    make_zip(&archive, &[("engine/tools/scc.exe", b"forged")]);
    let source = inspect(&archive).unwrap();
    let proposal = InstallPlan {
        archive_blake3: source.blake3,
        game_installation: game.canonicalize().unwrap(),
        status: crate::planning::PlanStatus::Reviewable,
        metadata_only: true,
        operations: vec![PlannedFile {
            root: "game".into(),
            source: "engine/tools/scc.exe".into(),
            destination: "engine/tools/scc.exe".into(),
            kind: "redscript-runtime".into(),
            bytes: 6,
            owned_directory: None,
        }],
        blockers: Vec::new(),
        skipped_generated_files: Vec::new(),
        kept_settings: Vec::new(),
        settings_folders: Vec::new(),
        content_base: None,
        content_root: None,
        overrides: Vec::new(),
    };
    assert!(store
        .install_operations_zip(&game, &archive, &proposal)
        .is_err());
    assert!(!game.join("engine").exists());
    assert!(store.installed(&game).unwrap().is_empty());
    assert!(store.pending().unwrap().is_empty());
}

#[cfg(target_os = "linux")]
#[test]
fn a_second_spelling_is_refused_on_disk_in_a_plan_and_against_a_claim() {
    let (_dir, mut store, game, archive) = fixture();
    let refused = |store: &mut Store, destinations: [&str; 2]| {
        let mut proposal = plan(&game, &archive);
        for (operation, destination) in proposal.operations.iter_mut().zip(destinations) {
            operation.destination = destination.into();
        }
        let error = store
            .install_operations_zip(&game, &archive, &proposal)
            .unwrap_err();
        assert!(format!("{error:#}").contains("CASE_COLLISION"), "{error:#}");
        assert!(store.pending().unwrap().is_empty());
    };

    refused(&mut store, ["Data/one.bin", "data/two.bin"]);
    fs::create_dir(game.join("Data")).unwrap();
    refused(&mut store, ["data/one.bin", "data/two.bin"]);
    fs::remove_dir(game.join("Data")).unwrap();

    store
        .install_operations_zip(&game, &archive, &plan(&game, &archive))
        .unwrap();
    fs::remove_dir_all(game.join("data")).unwrap();
    refused(&mut store, ["Data/one.bin", "Data/two.bin"]);
    assert!(!game.join("Data").exists());
}
