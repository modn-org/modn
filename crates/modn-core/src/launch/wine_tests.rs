use super::override_warning;
use crate::state::Store;
use std::fs;

fn warning(files: &[&str], present: &[&str]) -> Option<String> {
    let temp = tempfile::tempdir().expect("fixture");
    let game = temp.path().join("game");
    for path in present {
        let path = game.join(path);
        fs::create_dir_all(path.parent().expect("parent")).expect("folder");
        fs::write(path, b"fixture").expect("file");
    }
    let game = game.canonicalize().expect("game");
    let store = Store::open(&temp.path().join("state.sqlite")).expect("store");
    let game_text = game.to_string_lossy();
    store
        .connection
        .execute(
            "INSERT INTO managed_packages (id, game_path, archive_blake3)
             VALUES ('fixture', ?1, 'fixture')",
            [&game_text],
        )
        .expect("package");
    for path in files {
        store
            .connection
            .execute(
                "INSERT INTO managed_files
                 (game_path, path_key, relative_path, package_id, blake3, bytes)
                 VALUES (?1, ?2, ?2, 'fixture', 'fixture', 7)",
                [&game_text, *path],
            )
            .expect("file row");
    }
    override_warning(&store, &game).expect("check")
}

#[test]
fn proxy_libraries_beside_the_game_need_one_override() {
    let files = ["bin/x64/winmm.dll", "bin/x64/version.dll"];
    let warning =
        warning(&files, &[files[0], files[1], "bin/x64/Game.exe"]).expect("override warning");

    assert!(
        warning.starts_with("LAUNCH_WINE_DLL_OVERRIDE:"),
        "{warning}"
    );
    assert!(
        warning.ends_with("WINEDLLOVERRIDES=\"version,winmm=n,b\" %command%"),
        "{warning}"
    );
}

#[test]
fn other_libraries_need_no_override() {
    for (files, present) in [
        (vec!["plugin.dll"], vec!["plugin.dll", "Game.exe"]),
        (
            vec!["mods/version.dll"],
            vec!["mods/version.dll", "Game.exe"],
        ),
        (vec!["version.dll"], vec!["Game.exe"]),
        (vec![], vec!["version.dll", "Game.exe"]),
    ] {
        assert_eq!(warning(&files, &present), None, "{files:?}");
    }
}
