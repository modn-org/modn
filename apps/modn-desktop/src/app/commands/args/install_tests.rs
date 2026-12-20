use super::*;
use std::path::{Path, PathBuf};

fn game() -> Game {
    Game {
        game_id: "balatro".into(),
        path: PathBuf::from(r"C:\games\balatro"),
    }
}

fn archive() -> PathBuf {
    PathBuf::from(r"C:\mods\example.zip")
}

fn selections() -> PathBuf {
    PathBuf::from(r"C:\Temp\choices.json")
}

fn strings(args: &[OsString]) -> Vec<String> {
    args.iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

fn ok(args: Result<Vec<OsString>, CommandError>) -> Vec<OsString> {
    args.expect("valid argument vector")
}

fn review() -> String {
    "a".repeat(64)
}

#[test]
fn fomod_show_asks_for_null_when_the_archive_has_no_installer() {
    assert_eq!(
        strings(&fomod_show(Path::new(r"C:\mods\example.zip"))),
        vec!["fomod", "show", r"C:\mods\example.zip", "--if-present"]
    );
}

#[test]
fn fomod_archive_dry_run_and_commit_carry_the_selections_and_review() {
    let review = review();
    let preview = ok(fomod_archive_dry_run(
        &game(),
        &archive(),
        &selections(),
        false,
        &[],
    ));
    assert_eq!(
        strings(&preview),
        vec![
            "--game",
            "balatro",
            "install",
            r"C:\mods\example.zip",
            r"--fomod=C:\Temp\choices.json",
            "--dry-run",
            "--path",
            r"C:\games\balatro"
        ]
    );
    let commit = ok(fomod_archive_commit(
        &game(),
        &archive(),
        &selections(),
        true,
        &["bin/tool.exe".to_string()],
        &review,
    ));
    assert_eq!(
        strings(&commit),
        vec![
            "--game",
            "balatro",
            "install",
            r"C:\mods\example.zip",
            r"--fomod=C:\Temp\choices.json",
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
fn fomod_nxm_direct_preview_and_commit_carry_the_link_and_selections() {
    let link = "nxm://balatro/mods/1/files/2?key=fixture&expires=9";
    let review = review();
    let preview = ok(fomod_nxm_direct_dry_run(
        &game(),
        link,
        &selections(),
        false,
        &[],
    ));
    assert_eq!(
        strings(&preview),
        vec![
            "--game",
            "balatro",
            "install",
            link,
            "--dry-run",
            "--download",
            r"--fomod=C:\Temp\choices.json",
            "--path",
            r"C:\games\balatro"
        ]
    );
    let commit = ok(fomod_nxm_direct_commit(
        &game(),
        link,
        &selections(),
        true,
        &["bin/tool.exe".to_string()],
        &review,
    ));
    let commit = strings(&commit);
    assert_eq!(
        commit,
        vec![
            "--game",
            "balatro",
            "install",
            link,
            r"--fomod=C:\Temp\choices.json",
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
    assert!(!commit.iter().any(|arg| arg == "--download"));
    assert!(!commit.iter().any(|arg| arg == "--dry-run"));
}

#[test]
fn install_mod_commit_confirms_without_a_review_identity() {
    let commit = strings(&ok(install_mod_commit(&game(), "lovely", false, &[])));
    assert_eq!(
        commit,
        vec![
            "--game",
            "balatro",
            "install",
            "lovely",
            "--yes",
            "--path",
            r"C:\games\balatro"
        ]
    );
    assert!(!commit.iter().any(|arg| arg == "--review"));
}

#[test]
fn archive_and_nxm_commits_emit_exactly_one_review_pair() {
    let review = review();
    let archive_commit = strings(&ok(install_archive_commit(
        &game(),
        &archive(),
        false,
        &[],
        &review,
    )));
    assert_eq!(
        archive_commit,
        vec![
            "--game",
            "balatro",
            "install",
            r"C:\mods\example.zip",
            "--yes",
            "--review",
            &review,
            "--path",
            r"C:\games\balatro"
        ]
    );
    let link = "nxm://balatro/mods/1/files/2?key=fixture&expires=9";
    let direct: Vec<String> = ok(nxm_direct_commit(&game(), link, false, &[], &review))
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        direct,
        vec![
            "--game",
            "balatro",
            "install",
            "nxm://balatro/mods/1/files/2?key=fixture&expires=9",
            "--yes",
            "--review",
            &review,
            "--path",
            r"C:\games\balatro"
        ]
    );
    for args in [&archive_commit, &direct] {
        assert_eq!(
            args.iter().filter(|arg| arg.as_str() == "--review").count(),
            1
        );
    }
}

#[test]
fn approval_flags_are_omitted_until_requested() {
    let args = [
        ok(install_archive_dry_run(&game(), &archive(), false, &[])),
        ok(install_archive_commit(
            &game(),
            &archive(),
            false,
            &[],
            &review(),
        )),
        ok(install_mod_commit(&game(), "lovely", false, &[])),
        ok(nxm_direct_dry_run(&game(), "nxm://x", false, &[])),
        ok(nxm_direct_commit(&game(), "nxm://x", false, &[], &review())),
        ok(fomod_archive_dry_run(
            &game(),
            &archive(),
            &selections(),
            false,
            &[],
        )),
        ok(fomod_archive_commit(
            &game(),
            &archive(),
            &selections(),
            false,
            &[],
            &review(),
        )),
        ok(fomod_nxm_direct_dry_run(
            &game(),
            "nxm://x",
            &selections(),
            false,
            &[],
        )),
        ok(fomod_nxm_direct_commit(
            &game(),
            "nxm://x",
            &selections(),
            false,
            &[],
            &review(),
        )),
    ];
    for args in args {
        let text = strings(&args);
        assert!(
            !text.iter().any(|arg| arg == "--allow-native-injector"),
            "{text:?}"
        );
        assert!(
            !text.iter().any(|arg| arg == "--allow-executable"),
            "{text:?}"
        );
    }
}

#[test]
fn unsafe_executables_are_rejected_by_every_approval_builder() {
    let bad = ["bin/../tool.exe".to_string()];
    for result in [
        install_archive_dry_run(&game(), &archive(), false, &bad),
        install_archive_commit(&game(), &archive(), false, &bad, &review()),
        install_mod_commit(&game(), "lovely", false, &bad),
        nxm_direct_dry_run(&game(), "nxm://x", false, &bad),
        nxm_direct_commit(&game(), "nxm://x", false, &bad, &review()),
        fomod_archive_dry_run(&game(), &archive(), &selections(), false, &bad),
        fomod_archive_commit(&game(), &archive(), &selections(), false, &bad, &review()),
        fomod_nxm_direct_dry_run(&game(), "nxm://x", &selections(), false, &bad),
        fomod_nxm_direct_commit(&game(), "nxm://x", &selections(), false, &bad, &review()),
    ] {
        let error = result.expect_err("unsafe executable path must be rejected");
        assert_eq!(error.code(), "INVALID_EXECUTABLE");
    }
}

#[test]
fn fomod_flag_preserves_a_non_utf8_selections_path() {
    #[cfg(unix)]
    let selections = {
        use std::os::unix::ffi::OsStrExt;
        PathBuf::from(std::ffi::OsStr::from_bytes(b"choices-\xff.json"))
    };
    #[cfg(windows)]
    let selections = {
        use std::os::windows::ffi::OsStringExt;
        PathBuf::from(OsString::from_wide(&[
            0x63, 0x68, 0xD800, 0x2E, 0x6A, 0x73, 0x6F, 0x6E,
        ]))
    };
    let args = ok(fomod_archive_dry_run(
        &game(),
        &archive(),
        &selections,
        false,
        &[],
    ));
    let flag = args
        .iter()
        .find(|arg| arg.to_string_lossy().starts_with("--fomod="))
        .expect("fomod flag");
    let bytes = flag.as_os_str().as_encoded_bytes();
    assert!(bytes.starts_with(OsString::from("--fomod=").as_encoded_bytes()));
    assert!(bytes.ends_with(selections.as_os_str().as_encoded_bytes()));
}
