#![allow(
    dead_code,
    reason = "each integration test module uses a different subset of this fixture"
)]
//! Shared setup of the pack publish and import tests: a fixture bucket, a
//! mocked GitHub releases API and CLI helpers.

use super::catalog::{error, Fixture};
use super::github_mock::GitHubMock;
use super::main_bucket;
use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Output;
use zip::write::SimpleFileOptions;

pub struct Setup {
    pub fixture: Fixture,
    pub mock: GitHubMock,
    pub archive: PathBuf,
}

/// The `kit` bucket with `base` 1.0, which has only a manual source.
pub fn setup() -> Setup {
    let fixture = Fixture::new();
    let archive = fixture.temp.path().join("base.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&archive).expect("archive"));
    zip.start_file(
        "Demo/package/plugins/base.plugin",
        SimpleFileOptions::default(),
    )
    .expect("entry");
    zip.write_all(b"base").expect("payload");
    zip.finish().expect("finish");
    let digest = blake3::hash(&fs::read(&archive).expect("bytes"))
        .to_hex()
        .to_string();
    fixture.bucket("kit", "test-game", "base", &digest, &[]);
    fixture.register();
    Setup {
        fixture,
        mock: GitHubMock::new(),
        archive,
    }
}

pub fn run(setup: &Setup, args: &[&str]) -> Output {
    main_bucket::command(env!("CARGO_BIN_EXE_modn"))
        .arg("--state-dir")
        .arg(&setup.fixture.state)
        .env("MODN_GAME_MODULES_DIR", &setup.fixture.modules)
        .env("MODN_TEST_PACK_GITHUB_API", &setup.mock.address)
        .env("GITHUB_TOKEN", "test-token")
        .env("APPDATA", setup.fixture.temp.path().join("appdata"))
        .env(
            "MODN_APPDATA",
            setup.fixture.temp.path().join("modn-appdata"),
        )
        .args(args)
        .output()
        .expect("run CLI")
}

pub fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

pub fn keygen(setup: &Setup, name: &str) -> PathBuf {
    let keys = setup.fixture.temp.path().join(format!("keys-{name}"));
    let output = run(
        setup,
        &[
            "--json",
            "catalog",
            "keygen",
            "--out",
            &text(&keys),
            "--name",
            name,
        ],
    );
    assert!(output.status.success(), "{}", error(&output));
    keys.join(format!("{name}.key"))
}

pub fn install_base(setup: &Setup) {
    let archive = text(&setup.archive);
    let output = run(
        setup,
        &["--json", "install", "base", "--file", &archive, "--yes"],
    );
    assert!(output.status.success(), "{}", error(&output));
}

pub fn uninstall_base(setup: &Setup) {
    let output = run(setup, &["--json", "uninstall", "base", "--yes"]);
    assert!(output.status.success(), "{}", error(&output));
}

pub fn publish(setup: &Setup, key: &Path, tag: &str, extra: &[&str]) -> Output {
    let key = text(key);
    let archive = text(&setup.archive);
    let mut args = vec![
        "--json", "pack", "publish", "--github", "o/r", "--tag", tag, "--key", &key, "--file",
        &archive,
    ];
    args.extend_from_slice(extra);
    run(setup, &args)
}

pub fn import(setup: &Setup, tag: &str, extra: &[&str]) -> Output {
    let target = format!("github:o/r@{tag}");
    let mut args = vec!["--json", "pack", "import", &target, "--yes"];
    args.extend_from_slice(extra);
    run(setup, &args)
}

pub fn managed(setup: &Setup) -> usize {
    let output = run(setup, &["--json", "list"]);
    assert!(output.status.success(), "{}", error(&output));
    let list: Value = serde_json::from_slice(&output.stdout).expect("JSON");
    list.as_array().expect("array").len()
}

pub fn replace_asset(setup: &Setup, release: &str, name: &str, bytes: Option<Vec<u8>>) {
    let mut releases = setup.mock.releases.lock().expect("releases");
    let assets = releases.get_mut(release).expect("release");
    match bytes {
        Some(bytes) => assets.insert(name.to_owned(), bytes),
        None => assets.remove(name),
    };
}
