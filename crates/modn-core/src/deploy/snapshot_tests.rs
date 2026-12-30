use super::snapshot::{
    load_manifest, prune, record_changed, restore_full, restore_undo, take,
    verify_undo_preconditions, DeployChangeAction, DeployFileChange, RestoreSummary,
    SnapshotManifest,
};
use crate::deploy::GeneratedFileRecord;
use crate::error::{code_of, ErrorCode};
use crate::state::{link_directory, unlink_directory};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::tempdir;

const GAME_ID: &str = "cyberpunk-2077";

fn outputs() -> Vec<String> {
    vec!["mods".to_owned(), "r6/cache/modded".to_owned()]
}

fn write(root: &Path, relative: &str, contents: &[u8]) {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("parent");
    }
    fs::write(&path, contents).expect("write fixture");
}

fn digest(path: &Path) -> String {
    let contents = fs::read(path).expect("read digest input");
    blake3::hash(&contents).to_hex().to_string()
}

fn snapshot(state_root: &Path, installation: &Path, id: &str) -> PathBuf {
    take(
        state_root,
        id,
        GAME_ID,
        installation,
        &outputs(),
        Vec::new(),
    )
    .expect("take snapshot")
}

fn change(
    path: &str,
    action: DeployChangeAction,
    blake3_before: Option<String>,
    blake3_after: Option<String>,
    bytes_after: Option<u64>,
) -> DeployFileChange {
    DeployFileChange {
        root: "game".to_owned(),
        path: path.to_owned(),
        action,
        blake3_before,
        blake3_after,
        bytes_after,
    }
}

#[test]
fn full_restore_reverses_created_replaced_and_deleted_paths() {
    let temp = tempdir().expect("tempdir");
    let state = temp.path().join("state");
    fs::create_dir_all(&state).expect("state");
    let game = temp.path().join("game");
    write(&game, "mods/keep.txt", b"keep");
    write(&game, "mods/nested/deep.txt", b"deep");
    write(&game, "r6/cache/modded/old.bin", b"old");
    fs::create_dir_all(game.join("mods/empty")).expect("empty directory");
    let generated = GeneratedFileRecord {
        root: "game".to_owned(),
        relative_path: "mods/keep.txt".to_owned(),
        deploy_id: "earlier".to_owned(),
        blake3: digest(&game.join("mods/keep.txt")),
        bytes: 4,
    };
    let snapshot = take(
        &state,
        "deploy-one",
        GAME_ID,
        &game,
        &outputs(),
        vec![generated.clone()],
    )
    .expect("take");
    let manifest: SnapshotManifest = load_manifest(&snapshot).expect("manifest");
    assert_eq!(manifest.generated_before, vec![generated]);
    assert_eq!(manifest.changed, None);
    assert_eq!(manifest.files.len(), 3);

    fs::write(game.join("mods/keep.txt"), b"changed").expect("replace");
    fs::remove_file(game.join("r6/cache/modded/old.bin")).expect("delete");
    write(&game, "mods/new.txt", b"new");
    write(&game, "mods/extra/file.txt", b"extra");
    fs::remove_dir_all(game.join("mods/nested")).expect("remove directory");
    fs::remove_dir(game.join("mods/empty")).expect("remove empty directory");

    let summary = restore_full(&snapshot, &game).expect("restore full");

    assert_eq!(
        fs::read_to_string(game.join("mods/keep.txt")).expect("keep"),
        "keep"
    );
    assert_eq!(
        fs::read_to_string(game.join("r6/cache/modded/old.bin")).expect("old"),
        "old"
    );
    assert!(!game.join("mods/new.txt").exists());
    assert!(!game.join("mods/extra").exists());
    assert!(game.join("mods/nested").is_dir());
    assert!(game.join("mods/empty").is_dir());
    assert_eq!(
        fs::read_to_string(game.join("mods/nested/deep.txt")).expect("deep"),
        "deep"
    );
    assert_eq!(
        summary,
        RestoreSummary {
            files_restored: 3,
            files_deleted: 2,
            directories_created: 1,
            directories_removed: 1,
        }
    );
}

#[test]
fn full_restore_replaces_a_directory_with_the_recorded_file() {
    let temp = tempdir().expect("tempdir");
    let state = temp.path().join("state");
    fs::create_dir_all(&state).expect("state");
    let game = temp.path().join("game");
    write(&game, "mods/foo", b"recorded file");
    let snapshot = snapshot(&state, &game, "deploy-file-to-directory");
    fs::remove_file(game.join("mods/foo")).expect("remove file");
    write(&game, "mods/foo/bar.txt", b"bar");

    let summary = restore_full(&snapshot, &game).expect("restore full");

    assert_eq!(
        fs::read_to_string(game.join("mods/foo")).expect("restored file"),
        "recorded file"
    );
    assert_eq!(summary.files_restored, 1);
    assert_eq!(summary.files_deleted, 1);
    assert_eq!(summary.directories_removed, 1);
}

#[test]
fn full_restore_replaces_a_file_with_the_recorded_directory() {
    let temp = tempdir().expect("tempdir");
    let state = temp.path().join("state");
    fs::create_dir_all(&state).expect("state");
    let game = temp.path().join("game");
    write(&game, "mods/foo/bar.txt", b"recorded nested file");
    let snapshot = snapshot(&state, &game, "deploy-directory-to-file");
    fs::remove_dir_all(game.join("mods/foo")).expect("remove directory");
    fs::write(game.join("mods/foo"), b"replacement file").expect("replace with file");

    let summary = restore_full(&snapshot, &game).expect("restore full");

    assert_eq!(
        fs::read_to_string(game.join("mods/foo/bar.txt")).expect("restored nested file"),
        "recorded nested file"
    );
    assert_eq!(summary.files_restored, 1);
    assert_eq!(summary.files_deleted, 1);
}

#[test]
fn full_restore_refuses_a_corrupt_object_before_writing() {
    let temp = tempdir().expect("tempdir");
    let state = temp.path().join("state");
    fs::create_dir_all(&state).expect("state");
    let game = temp.path().join("game");
    write(&game, "mods/keep.txt", b"keep");
    let snapshot = snapshot(&state, &game, "deploy-corrupt");
    fs::write(snapshot.join("objects/0"), b"corrupt").expect("corrupt object");
    fs::write(game.join("mods/keep.txt"), b"changed").expect("replace");

    let error = restore_full(&snapshot, &game).expect_err("corrupt object");

    assert_eq!(code_of(&error), Some(ErrorCode::DeployFailed));
    assert_eq!(
        fs::read_to_string(game.join("mods/keep.txt")).expect("keep"),
        "changed"
    );
}

#[test]
fn take_refuses_a_link_inside_an_output() {
    let temp = tempdir().expect("tempdir");
    let state = temp.path().join("state");
    fs::create_dir_all(&state).expect("state");
    let game = temp.path().join("game");
    write(&game, "mods/real/file.txt", b"x");
    let outside = temp.path().join("outside");
    fs::create_dir_all(&outside).expect("outside");
    let link = game.join("mods").join("link");
    link_directory(&link, &outside);

    let result = take(
        &state,
        "deploy-link",
        GAME_ID,
        &game,
        &outputs(),
        Vec::new(),
    );
    unlink_directory(&link);

    let error = result.expect_err("link refuses");
    assert_eq!(code_of(&error), Some(ErrorCode::DeployOutputUnsafe));
}

#[test]
fn undo_restores_only_changed_paths_and_keeps_user_files() {
    let temp = tempdir().expect("tempdir");
    let state = temp.path().join("state");
    fs::create_dir_all(&state).expect("state");
    let game = temp.path().join("game");
    write(&game, "mods/replaced.txt", b"before");
    write(&game, "mods/deleted.txt", b"deleted-before");
    write(&game, "mods/unrelated.txt", b"unrelated");
    let snapshot = snapshot(&state, &game, "deploy-undo");
    let replaced_before = digest(&game.join("mods/replaced.txt"));
    let deleted_before = digest(&game.join("mods/deleted.txt"));

    fs::write(game.join("mods/replaced.txt"), b"after").expect("replace");
    fs::remove_file(game.join("mods/deleted.txt")).expect("delete");
    write(&game, "mods/created.txt", b"created");
    let created_after = digest(&game.join("mods/created.txt"));
    let replaced_after = digest(&game.join("mods/replaced.txt"));
    record_changed(
        &snapshot,
        &[
            change(
                "mods/created.txt",
                DeployChangeAction::Created,
                None,
                Some(created_after),
                Some(7),
            ),
            change(
                "mods/replaced.txt",
                DeployChangeAction::Replaced,
                Some(replaced_before),
                Some(replaced_after),
                Some(5),
            ),
            change(
                "mods/deleted.txt",
                DeployChangeAction::Deleted,
                Some(deleted_before),
                None,
                None,
            ),
        ],
    )
    .expect("record changed");
    assert!(load_manifest(&snapshot)
        .expect("manifest")
        .changed
        .is_some());
    write(&game, "mods/user-new.txt", b"user");

    let summary = restore_undo(&snapshot, &game).expect("undo restore");

    assert!(!game.join("mods/created.txt").exists());
    assert_eq!(
        fs::read_to_string(game.join("mods/replaced.txt")).expect("replaced"),
        "before"
    );
    assert_eq!(
        fs::read_to_string(game.join("mods/deleted.txt")).expect("deleted"),
        "deleted-before"
    );
    assert_eq!(
        fs::read_to_string(game.join("mods/unrelated.txt")).expect("unrelated"),
        "unrelated"
    );
    assert_eq!(
        fs::read_to_string(game.join("mods/user-new.txt")).expect("user"),
        "user"
    );
    assert_eq!(summary.files_restored, 2);
    assert_eq!(summary.files_deleted, 1);
}

#[cfg(target_os = "linux")]
#[test]
fn undo_refuses_a_second_spelling_of_a_deleted_file() {
    let temp = tempdir().expect("tempdir");
    let state = temp.path().join("state");
    fs::create_dir_all(&state).expect("state");
    let game = temp.path().join("game");
    write(&game, "mods/Pack/deleted.txt", b"before");
    let snapshot = snapshot(&state, &game, "deploy-undo");
    let before = digest(&game.join("mods/Pack/deleted.txt"));
    let deleted = change(
        "mods/Pack/deleted.txt",
        DeployChangeAction::Deleted,
        Some(before),
        None,
        None,
    );
    fs::remove_dir_all(game.join("mods/Pack")).expect("delete");

    record_changed(&snapshot, std::slice::from_ref(&deleted)).expect("record changed");
    write(&game, "mods/pack/user.txt", b"user");
    let error = restore_undo(&snapshot, &game).expect_err("a second spelling");
    assert_eq!(code_of(&error), Some(ErrorCode::UndoConflict));
    assert!(format!("{error:#}").contains("CASE_COLLISION"), "{error:#}");
    assert!(!game.join("mods/Pack").exists());

    fs::remove_dir_all(game.join("mods/pack")).expect("clear");
    write(&game, "mods/pack/deleted.txt", b"created");
    let created = change(
        "mods/pack/deleted.txt",
        DeployChangeAction::Created,
        None,
        Some(digest(&game.join("mods/pack/deleted.txt"))),
        Some(7),
    );
    record_changed(&snapshot, &[created, deleted]).expect("record changed");
    write(&game, "mods/pack/user.txt", b"user");
    let error = restore_undo(&snapshot, &game).expect_err("the user's file stays");
    assert_eq!(code_of(&error), Some(ErrorCode::UndoConflict));
    assert!(!game.join("mods/Pack").exists());

    fs::remove_file(game.join("mods/pack/user.txt")).expect("clear");
    fs::create_dir(game.join("mods/pack/empty")).expect("empty folder");
    restore_undo(&snapshot, &game).expect("the undo empties the other spelling");
    assert_eq!(
        fs::read(game.join("mods/Pack/deleted.txt")).expect("restored"),
        b"before"
    );
    assert!(!game.join("mods/pack").exists());
}

#[cfg(target_os = "linux")]
#[test]
fn undo_refuses_an_empty_folder_that_it_would_not_remove() {
    let temp = tempdir().expect("tempdir");
    let state = temp.path().join("state");
    fs::create_dir_all(&state).expect("state");
    let game = temp.path().join("game");
    write(&game, "mods/deleted.txt", b"before");
    let snapshot = snapshot(&state, &game, "deploy-undo");
    let deleted = change(
        "mods/deleted.txt",
        DeployChangeAction::Deleted,
        Some(digest(&game.join("mods/deleted.txt"))),
        None,
        None,
    );
    fs::remove_dir_all(game.join("mods")).expect("delete");
    record_changed(&snapshot, &[deleted]).expect("record changed");
    fs::create_dir(game.join("Mods")).expect("another spelling of the output");

    let error = restore_undo(&snapshot, &game).expect_err("the empty folder stays");
    assert_eq!(code_of(&error), Some(ErrorCode::UndoConflict));
    assert!(!game.join("mods").exists());
    fs::remove_dir(game.join("Mods")).expect("clear");
    restore_undo(&snapshot, &game).expect("no other spelling");
    assert!(game.join("mods/deleted.txt").is_file());
}

#[cfg(target_os = "linux")]
#[test]
fn undo_keeps_two_spellings_that_the_deploy_found() {
    let temp = tempdir().expect("tempdir");
    let state = temp.path().join("state");
    fs::create_dir_all(&state).expect("state");
    let game = temp.path().join("game");
    write(&game, "mods/Pack/deleted.txt", b"before");
    write(&game, "mods/pack/other.txt", b"other");
    let snapshot = snapshot(&state, &game, "deploy-undo");
    let deleted = change(
        "mods/Pack/deleted.txt",
        DeployChangeAction::Deleted,
        Some(digest(&game.join("mods/Pack/deleted.txt"))),
        None,
        None,
    );
    fs::remove_dir_all(game.join("mods/Pack")).expect("delete");
    record_changed(&snapshot, &[deleted]).expect("record changed");

    restore_undo(&snapshot, &game).expect("both spellings were there before");
    for (path, bytes) in [
        ("mods/Pack/deleted.txt", "before"),
        ("mods/pack/other.txt", "other"),
    ] {
        assert_eq!(fs::read_to_string(game.join(path)).expect(path), bytes);
    }
}

#[test]
fn undo_refuses_an_external_edit_before_writing() {
    let temp = tempdir().expect("tempdir");
    let state = temp.path().join("state");
    fs::create_dir_all(&state).expect("state");
    let game = temp.path().join("game");
    write(&game, "mods/replaced.txt", b"before");
    let snapshot = snapshot(&state, &game, "deploy-conflict");
    let before = digest(&game.join("mods/replaced.txt"));
    fs::write(game.join("mods/replaced.txt"), b"after").expect("replace");
    write(&game, "mods/created.txt", b"created");
    let created_after = digest(&game.join("mods/created.txt"));
    let after = digest(&game.join("mods/replaced.txt"));
    record_changed(
        &snapshot,
        &[
            change(
                "mods/created.txt",
                DeployChangeAction::Created,
                None,
                Some(created_after),
                Some(7),
            ),
            change(
                "mods/replaced.txt",
                DeployChangeAction::Replaced,
                Some(before),
                Some(after),
                Some(5),
            ),
        ],
    )
    .expect("record changed");
    verify_undo_preconditions(&snapshot, &game).expect("preconditions");
    fs::write(game.join("mods/replaced.txt"), b"user edit").expect("user edit");

    let error = restore_undo(&snapshot, &game).expect_err("external edit");

    assert_eq!(code_of(&error), Some(ErrorCode::UndoConflict));
    assert!(game.join("mods/created.txt").exists());
    assert_eq!(
        fs::read_to_string(game.join("mods/replaced.txt")).expect("edit"),
        "user edit"
    );
}

#[test]
fn undo_refuses_a_missing_or_uncommitted_snapshot() {
    let temp = tempdir().expect("tempdir");
    let state = temp.path().join("state");
    fs::create_dir_all(&state).expect("state");
    let game = temp.path().join("game");
    write(&game, "mods/keep.txt", b"keep");

    let error = restore_undo(&state.join("deploy-missing"), &game).expect_err("missing");
    assert_eq!(code_of(&error), Some(ErrorCode::DeploySnapshotMissing));

    let snapshot = snapshot(&state, &game, "deploy-uncommitted");
    let error = restore_undo(&snapshot, &game).expect_err("uncommitted");
    assert_eq!(code_of(&error), Some(ErrorCode::DeploySnapshotMissing));
}

#[test]
fn prune_keeps_named_snapshots_and_other_installations() {
    let temp = tempdir().expect("tempdir");
    let state = temp.path().join("state");
    fs::create_dir_all(&state).expect("state");
    let first = temp.path().join("first");
    let second = temp.path().join("second");
    write(&first, "mods/file.txt", b"first");
    write(&second, "mods/file.txt", b"second");
    let keep = snapshot(&state, &first, "keep");
    let drop = snapshot(&state, &first, "drop");
    let other = snapshot(&state, &second, "other");
    let keep_name = keep
        .file_name()
        .expect("name")
        .to_string_lossy()
        .into_owned();

    let removed = prune(&state, &first, &HashSet::from([keep_name])).expect("prune");

    assert_eq!(removed, 1);
    assert!(keep.is_dir());
    assert!(!drop.exists());
    assert!(other.is_dir());
}
