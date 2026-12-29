use super::*;
use std::path::PathBuf;

pub(super) fn strings(args: Vec<OsString>) -> Vec<String> {
    args.into_iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

pub(super) fn game() -> Game {
    Game {
        game_id: "balatro".into(),
        path: PathBuf::from(r"C:\games\balatro"),
    }
}

fn archive() -> PathBuf {
    PathBuf::from(r"C:\mods\example.zip")
}

fn installed() -> serde_json::Value {
    serde_json::json!([
        {
            "id": "txn-1",
            "catalog": {"bucket": "main", "game_id": "balatro", "mod_id": "lovely"},
        },
        {
            "id": "txn-2",
            "catalog": null,
            "mod_id": "fixture-mod",
        }
    ])
}

#[test]
fn list_games_runs_the_registration_listing() {
    assert_eq!(strings(list_games()), vec!["game", "list"]);
}

#[test]
fn list_packages_selects_the_installation() {
    assert_eq!(
        strings(list_packages(&game())),
        vec!["--game", "balatro", "list", "--path", r"C:\games\balatro"]
    );
}

#[test]
fn catalog_passes_one_trimmed_query() {
    assert_eq!(
        strings(catalog("balatro", None)),
        vec!["--game", "balatro", "search"]
    );
    assert_eq!(
        strings(catalog("balatro", Some("lovely"))),
        vec!["--game", "balatro", "search", "lovely"]
    );
}

pub(super) fn ok(args: Result<Vec<OsString>, CommandError>) -> Vec<OsString> {
    args.expect("valid argument vector")
}

#[test]
fn install_archive_dry_run_and_commit_vectors() {
    let review = "a".repeat(64);
    assert_eq!(
        strings(ok(install_archive_dry_run(&game(), &archive(), false, &[]))),
        vec![
            "--game",
            "balatro",
            "install",
            r"C:\mods\example.zip",
            "--dry-run",
            "--path",
            r"C:\games\balatro"
        ]
    );
    assert_eq!(
        strings(ok(install_archive_commit(
            &game(),
            &archive(),
            true,
            &["bin/tool.exe".to_string()],
            &review
        ))),
        vec![
            "--game",
            "balatro",
            "install",
            r"C:\mods\example.zip",
            "--yes",
            "--review",
            &review,
            "--path",
            r"C:\games\balatro",
            "--allow-native-injector",
            "--allow-executable",
            "bin/tool.exe"
        ]
    );
}

#[test]
fn install_archive_passes_no_approval_until_the_webview_asks() {
    let commit = strings(ok(install_archive_commit(
        &game(),
        &archive(),
        false,
        &[],
        &"a".repeat(64),
    )));
    assert!(!commit.iter().any(|arg| arg == "--allow-native-injector"));
    assert!(!commit.iter().any(|arg| arg == "--allow-executable"));
}

#[test]
fn commit_emits_one_flag_pair_for_zero_one_and_two_executables() {
    let zero = strings(ok(install_mod_commit(&game(), "lovely", false, &[])));
    assert!(!zero.iter().any(|arg| arg == "--allow-executable"));

    let one = strings(ok(install_mod_commit(
        &game(),
        "lovely",
        false,
        &["bin/a.exe".to_string()],
    )));
    assert_eq!(
        one.iter()
            .filter(|arg| arg.as_str() == "--allow-executable")
            .count(),
        1
    );
    assert!(
        one.windows(2)
            .any(|pair| pair == ["--allow-executable", "bin/a.exe"])
    );

    let two = strings(ok(install_archive_commit(
        &game(),
        &archive(),
        false,
        &["bin/a.exe".to_string(), "bin/b.exe".to_string()],
        &"a".repeat(64),
    )));
    assert_eq!(
        two.iter()
            .filter(|arg| arg.as_str() == "--allow-executable")
            .count(),
        2
    );
    assert!(
        two.windows(2)
            .any(|pair| pair == ["--allow-executable", "bin/a.exe"])
    );
    assert!(
        two.windows(2)
            .any(|pair| pair == ["--allow-executable", "bin/b.exe"])
    );
}

#[test]
fn unsafe_executable_paths_are_rejected_without_a_process() {
    for path in [
        "",
        r"C:\tools\tool.exe",
        "C:tool.exe",
        "/tools/tool.exe",
        r"\tools\tool.exe",
        "bin/../tool.exe",
        r"bin\..\tool.exe",
        "--allow-native-injector",
        "-x",
    ] {
        let error = install_archive_commit(
            &game(),
            &archive(),
            false,
            &[path.to_string()],
            &"a".repeat(64),
        )
        .expect_err("unsafe executable path must be rejected");
        assert_eq!(error.code(), "INVALID_EXECUTABLE", "path: {path:?}");
    }
}

#[test]
fn uninstall_selects_the_package_and_never_forces() {
    assert_eq!(
        strings(uninstall(&game(), "txn-1")),
        vec![
            "--game",
            "balatro",
            "uninstall",
            "txn-1",
            "--yes",
            "--path",
            r"C:\games\balatro"
        ]
    );
}

#[test]
fn install_mod_commit_vector() {
    assert_eq!(
        strings(ok(install_mod_commit(
            &game(),
            "main/balatro/lovely",
            true,
            &["bin/a.exe".to_string(), "bin/b.exe".to_string()]
        ))),
        vec![
            "--game",
            "balatro",
            "install",
            "main/balatro/lovely",
            "--yes",
            "--path",
            r"C:\games\balatro",
            "--allow-native-injector",
            "--allow-executable",
            "bin/a.exe",
            "--allow-executable",
            "bin/b.exe"
        ]
    );
}

#[test]
fn nxm_direct_vectors_carry_the_link_as_the_target() {
    let link = "nxm://balatro/mods/1/files/2?key=fixture&expires=9";
    assert_eq!(
        strings(ok(nxm_direct_dry_run(
            &game(),
            link,
            true,
            &["bin/a.exe".into()]
        ))),
        vec![
            "--game",
            "balatro",
            "install",
            link,
            "--dry-run",
            "--download",
            "--path",
            r"C:\games\balatro",
            "--allow-native-injector",
            "--allow-executable",
            "bin/a.exe"
        ]
    );
    let commit = strings(ok(nxm_direct_commit(
        &game(),
        link,
        false,
        &[],
        &"a".repeat(64),
    )));
    assert_eq!(
        commit,
        vec![
            "--game",
            "balatro",
            "install",
            link,
            "--yes",
            "--review",
            &"a".repeat(64),
            "--path",
            r"C:\games\balatro"
        ]
    );
    assert!(!commit.iter().any(|arg| arg == "--download"));
    assert_eq!(strings(cache_show(6945)), vec!["cache", "show", "6945"]);
}

#[test]
fn plan_install_is_a_dry_run_without_approvals() {
    assert_eq!(
        strings(plan_install(&game(), "lovely")),
        vec![
            "--game",
            "balatro",
            "install",
            "lovely",
            "--dry-run",
            "--path",
            r"C:\games\balatro"
        ]
    );
}

#[test]
fn update_selects_the_qualified_catalog_name_and_commits() {
    assert_eq!(
        strings(ok(update(&game(), &installed(), "txn-1", false, &[]))),
        vec![
            "--game",
            "balatro",
            "update",
            "main/balatro/lovely",
            "--yes",
            "--path",
            r"C:\games\balatro"
        ]
    );
    assert_eq!(
        strings(ok(update(
            &game(),
            &installed(),
            "txn-1",
            true,
            &["bin/tool.exe".to_string()]
        ))),
        vec![
            "--game",
            "balatro",
            "update",
            "main/balatro/lovely",
            "--yes",
            "--path",
            r"C:\games\balatro",
            "--allow-native-injector",
            "--allow-executable",
            "bin/tool.exe"
        ]
    );
}

#[test]
fn update_refuses_a_package_without_a_catalog_name() {
    let error = update(&game(), &installed(), "txn-2", false, &[])
        .expect_err("a standalone package has no update target");
    assert_eq!(error.code(), "UPDATE_FAILED");
}

#[test]
fn update_refuses_an_unknown_package() {
    let error = update(&game(), &installed(), "txn-missing", false, &[])
        .expect_err("the inventory does not list this package");
    assert_eq!(error.code(), "MOD_NOT_FOUND");
}

#[test]
fn history_uses_the_game_selection() {
    assert_eq!(
        strings(history("balatro")),
        vec!["--game", "balatro", "history"]
    );
}

#[test]
fn undo_names_the_operation_and_confirms() {
    assert_eq!(
        strings(ok(undo("txn-SmOXgO", false, &[]))),
        vec!["undo", "txn-SmOXgO", "--yes"]
    );
}

#[test]
fn undo_passes_the_approvals_the_webview_sent() {
    assert_eq!(
        strings(ok(undo(
            "txn-SmOXgO",
            true,
            &["tools/helper.exe".to_string()]
        ))),
        vec![
            "undo",
            "txn-SmOXgO",
            "--yes",
            "--allow-native-injector",
            "--allow-executable",
            "tools/helper.exe"
        ]
    );
}

#[test]
fn undo_rejects_unsafe_executable_paths_before_a_process() {
    for path in [
        "",
        r"C:\tools\tool.exe",
        "C:tool.exe",
        "/tools/tool.exe",
        r"\tools\tool.exe",
        "bin/../tool.exe",
        r"bin\..\tool.exe",
        "--allow-native-injector",
        "-x",
    ] {
        let error = undo("txn-SmOXgO", false, &[path.to_string()])
            .expect_err("unsafe executable path must be rejected");
        assert_eq!(error.code(), "INVALID_EXECUTABLE", "path: {path:?}");
    }
}

#[test]
fn detect_games_never_registers() {
    let args = strings(detect_games());
    assert_eq!(args, vec!["game", "detect"]);
    assert!(!args.iter().any(|arg| arg == "--register"));
}

#[test]
fn game_add_registers_the_chosen_folder() {
    assert_eq!(
        strings(game_add("balatro", Path::new(r"C:\games\balatro"))),
        vec!["game", "add", "balatro", "--path", r"C:\games\balatro"]
    );
}

#[test]
fn game_remove_names_the_installation() {
    assert_eq!(
        strings(game_remove("balatro", Path::new(r"C:\games\balatro"))),
        vec!["game", "remove", "balatro", "--path", r"C:\games\balatro"]
    );
}

#[test]
fn play_selects_the_installation() {
    assert_eq!(
        strings(play("balatro", Path::new(r"C:\games\balatro"))),
        vec!["play", "balatro", "--path", r"C:\games\balatro"]
    );
}

#[test]
fn diagnostics_runs_doctor() {
    assert_eq!(strings(diagnostics()), vec!["doctor"]);
}

#[test]
fn no_write_builder_emits_force_or_adoption_flags() {
    let mut all = Vec::new();
    all.extend(ok(install_archive_dry_run(
        &game(),
        &archive(),
        true,
        &["bin/tool.exe".to_string()],
    )));
    all.extend(ok(install_archive_commit(
        &game(),
        &archive(),
        true,
        &["bin/tool.exe".to_string()],
        &"a".repeat(64),
    )));
    all.extend(ok(install_mod_commit(
        &game(),
        "lovely",
        true,
        &["bin/tool.exe".to_string()],
    )));
    all.extend(uninstall(&game(), "txn-1"));
    all.extend(ok(update(&game(), &installed(), "txn-1", true, &[])));
    all.extend(ok(undo("txn-1", true, &["bin/tool.exe".to_string()])));
    let text = strings(all);
    for forbidden in ["--force", "--adopt", "--include-deps", "--cascade"] {
        assert!(
            !text.iter().any(|arg| arg == forbidden),
            "{forbidden} appeared"
        );
    }
}

#[test]
fn media_names_the_game_and_the_mod_and_refuses_other_text() {
    assert_eq!(
        strings(media("balatro", "lovely").expect("valid ids")),
        ["--game", "balatro", "media", "lovely"]
    );
    for (game, mod_id) in [
        ("balatro", "--index"),
        ("Balatro", "lovely"),
        ("balatro", "../x"),
    ] {
        assert!(media(game, mod_id).is_err(), "{game} {mod_id}");
    }
}

fn listed(bucket: &str, mod_id: &str) -> CatalogMod {
    CatalogMod {
        bucket: bucket.into(),
        mod_id: mod_id.into(),
    }
}

#[test]
fn thumbnails_name_each_mod_by_bucket_and_refuse_other_text() {
    let mods = [listed("main", "lovely"), listed("community", "lovely")];
    assert_eq!(
        strings(thumbnails("balatro", &mods).expect("valid ids")),
        [
            "--game",
            "balatro",
            "media",
            "--thumbnails",
            "main/balatro/lovely",
            "community/balatro/lovely"
        ]
    );
    for refused in [listed("--json", "lovely"), listed("main", "a/b")] {
        assert!(thumbnails("balatro", &[refused]).is_err());
    }
    assert!(thumbnails("balatro", &[]).is_err());
    let many = vec![listed("main", "lovely"); THUMBNAIL_BATCH_LIMIT + 1];
    assert!(thumbnails("balatro", &many).is_err());
}
