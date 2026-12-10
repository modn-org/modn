#[path = "support/main_bucket.rs"]
mod main_bucket;

#[path = "support/git_command.rs"]
mod git_command;

use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

fn git(directory: &Path, arguments: &[&str]) -> String {
    let output = git_command::git_command()
        .current_dir(directory)
        .args(arguments)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {arguments:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .expect("git output")
        .trim()
        .to_owned()
}

fn bare_repo(base: &Path, owner: &str, repo: &str, files: &[(&str, &[u8])]) -> String {
    let work = base.join(format!("work-{owner}-{repo}"));
    for (relative, bytes) in files {
        let path = work.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("work parent");
        }
        fs::write(&path, bytes).expect("work file");
    }
    git(&work, &["init", "--initial-branch=main"]);
    git(&work, &["add", "."]);
    git(
        &work,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "commit",
            "-m",
            "pinned",
        ],
    );
    let commit = git(&work, &["rev-parse", "HEAD"]);
    let bare_parent = base.join(owner);
    fs::create_dir_all(&bare_parent).expect("bare parent");
    let bare = bare_parent.join(format!("{repo}.git"));
    git(
        base,
        &[
            "clone",
            "--bare",
            "--no-local",
            "--",
            work.to_str().expect("work path"),
            bare.to_str().expect("bare path"),
        ],
    );
    commit
}

fn file_url(path: &Path) -> String {
    let path = path.to_string_lossy().replace('\\', "/");
    if path.starts_with('/') {
        format!("file://{path}")
    } else {
        format!("file:///{path}")
    }
}

fn run_balatro(
    state: &Path,
    modules: &Path,
    appdata: &Path,
    remote_base: &Path,
    args: &[&str],
) -> Output {
    main_bucket::command(env!("CARGO_BIN_EXE_modn"))
        .arg("--state-dir")
        .arg(state)
        .env("MODN_GAME_MODULES_DIR", modules)
        .env("MODN_APPDATA", appdata)
        .env("APPDATA", appdata)
        .env("MODN_TEST_GIT_REMOTE_BASE", file_url(remote_base))
        .args(args)
        .output()
        .expect("run modn")
}

fn error(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn setup_balatro_fixture(root: &Path) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
    let state = root.join("manager");
    main_bucket::seed_state(&state);
    let modules = root.join("modules");
    let cyberpunk_src =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../buckets/main/games/cyberpunk-2077");
    main_bucket::copy_main_module(&cyberpunk_src, &modules.join("cyberpunk-2077"));
    let balatro_src =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../buckets/main/games/balatro");
    main_bucket::copy_main_module(&balatro_src, &modules.join("balatro"));
    let game = root.join("balatro-game");
    fs::create_dir_all(&game).expect("game dir");
    fs::write(game.join("Balatro.exe"), b"marker").expect("marker");
    let appdata = root.join("appdata");
    fs::create_dir_all(&appdata).expect("appdata");
    (state, modules, game, appdata)
}

#[test]
fn flat_root_git_mod_installs_under_repo_wrapper_and_smods_stays_under_smods() {
    let temp = tempfile::tempdir().expect("tempdir");
    let (state, modules, game, appdata) = setup_balatro_fixture(temp.path());
    let remote_base = temp.path().join("repos");
    fs::create_dir_all(&remote_base).expect("repos dir");

    let handy_commit = bare_repo(
        &remote_base,
        "fixture",
        "HandyBalatro",
        &[
            ("metadata.json", br#"{"id":"handy","name":"Handy"}"#),
            ("main.lua", b"return 'handy'"),
        ],
    );
    let smods_commit = bare_repo(
        &remote_base,
        "Steamodded",
        "smods",
        &[
            ("smods.json", br#"{"id":"smods","name":"Steamodded"}"#),
            ("src/core.lua", b"return 'smods'"),
            ("lovely/core.toml", b"manifest_version = \"1.0.0\"\n"),
        ],
    );

    let bucket = temp.path().join("balatro-git-bucket");
    let mods_dir = bucket.join("mods/balatro");
    fs::create_dir_all(&mods_dir).expect("bucket mods dir");
    fs::write(
        bucket.join("bucket.json"),
        br#"{"schema_version":2,"name":"balatro-git","title":"Balatro Git Fixture"}"#,
    )
    .expect("bucket.json");
    fs::write(
        mods_dir.join("handy.json"),
        serde_json::to_vec(&json!({
            "schema_version": 2,
            "id": "handy",
            "game": "balatro",
            "name": "Handy Balatro",
            "version": "1.0.0",
            "sources": [{
                "kind": "git",
                "repository": "fixture/HandyBalatro",
                "commit": handy_commit,
            }],
        }))
        .expect("handy manifest"),
    )
    .expect("write handy.json");
    fs::write(
        mods_dir.join("smods.json"),
        serde_json::to_vec(&json!({
            "schema_version": 2,
            "id": "smods",
            "game": "balatro",
            "name": "Steamodded",
            "version": "1.0.0",
            "sources": [{
                "kind": "git",
                "repository": "Steamodded/smods",
                "commit": smods_commit,
            }],
        }))
        .expect("smods manifest"),
    )
    .expect("write smods.json");

    let game_str = game.to_str().expect("game path");
    let bucket_str = bucket.to_str().expect("bucket path");

    let add_game = run_balatro(
        &state,
        &modules,
        &appdata,
        &remote_base,
        &["game", "add", "balatro", "--path", game_str],
    );
    assert!(add_game.status.success(), "{}", error(&add_game));

    let add_bucket = run_balatro(
        &state,
        &modules,
        &appdata,
        &remote_base,
        &["bucket", "add", "balatro-git", bucket_str],
    );
    assert!(add_bucket.status.success(), "{}", error(&add_bucket));

    let install_handy = run_balatro(
        &state,
        &modules,
        &appdata,
        &remote_base,
        &[
            "--game",
            "balatro",
            "install",
            "balatro-git/balatro/handy",
            "--path",
            game_str,
            "--yes",
        ],
    );
    assert!(install_handy.status.success(), "{}", error(&install_handy));

    let content_root = appdata.join("Balatro/Mods");
    assert!(
        content_root.join("HandyBalatro/metadata.json").is_file(),
        "flat-root Git mod must install under <repo>/metadata.json"
    );
    assert!(
        content_root.join("HandyBalatro/main.lua").is_file(),
        "flat-root Git mod must install under <repo>/main.lua"
    );

    let install_smods = run_balatro(
        &state,
        &modules,
        &appdata,
        &remote_base,
        &[
            "--game",
            "balatro",
            "install",
            "balatro-git/balatro/smods",
            "--path",
            game_str,
            "--yes",
        ],
    );
    assert!(install_smods.status.success(), "{}", error(&install_smods));

    assert!(
        content_root.join("smods/smods.json").is_file(),
        "Steamodded/smods must continue installing under smods/"
    );
    assert!(content_root.join("smods/src/core.lua").is_file());
    assert!(content_root.join("smods/lovely/core.toml").is_file());
}
