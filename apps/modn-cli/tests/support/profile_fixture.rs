#[path = "main_bucket.rs"]
mod main_bucket;

use serde_json::Value;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;

pub struct ProfileFixture {
    _root: TempDir,
    game: PathBuf,
    state: PathBuf,
    data: PathBuf,
    archives: PathBuf,
}

impl ProfileFixture {
    pub fn new() -> Self {
        let root = tempfile::tempdir().expect("fixture");
        let game = root.path().join("game");
        fs::create_dir_all(game.join("bin/x64")).expect("game directory");
        fs::write(game.join("bin/x64/Cyberpunk2077.exe"), b"game").expect("game marker");
        let state = root.path().join("state");
        main_bucket::seed_state(&state);
        let data = root.path().join("data");
        fs::create_dir_all(&data).expect("data directory");
        let archives = root.path().join("archives");
        fs::create_dir_all(&archives).expect("archive directory");
        let game = game.canonicalize().expect("canonical game");
        let fixture = Self {
            _root: root,
            game,
            state,
            data,
            archives,
        };
        let output = fixture.run(&[
            "game",
            "add",
            "cyberpunk-2077",
            "--path",
            fixture.game.to_str().expect("game path"),
        ]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        fixture
    }

    pub fn game(&self) -> &Path {
        &self.game
    }

    pub fn state(&self) -> &Path {
        &self.state
    }

    pub fn command(&self) -> Command {
        let mut command = Command::new(main_bucket::modn_binary());
        command
            .env("LOCALAPPDATA", &self.data)
            .env("APPDATA", &self.data)
            .env("MODN_APPDATA", &self.data)
            .env(
                "MODN_TEST_MAIN_BUCKET_PUBLIC_KEY",
                main_bucket::test_public_key(),
            )
            .arg("--game")
            .arg("cyberpunk-2077")
            .arg("--state-dir")
            .arg(&self.state);
        command
    }

    pub fn run(&self, args: &[&str]) -> Output {
        self.command()
            .args(args)
            .output()
            .expect("run the modn binary")
    }

    pub fn json(&self, args: &[&str]) -> Value {
        let output = self.command().arg("--json").args(args).output();
        let output = output.expect("run the modn binary");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).expect("JSON output")
    }

    pub fn error(&self, args: &[&str]) -> (String, String) {
        let output = self
            .command()
            .arg("--json")
            .args(args)
            .output()
            .expect("run the modn binary");
        assert!(
            !output.status.success(),
            "the command unexpectedly succeeded"
        );
        let value: Value = serde_json::from_slice(&output.stderr).expect("JSON error");
        (
            value["error"].as_str().expect("error code").to_owned(),
            value["message"].as_str().expect("error message").to_owned(),
        )
    }

    pub fn install(&self, name: &str) -> Value {
        let archive = self.archives.join(format!("{name}.zip"));
        let file = File::create(&archive).expect("archive");
        let mut zip = zip::ZipWriter::new(file);
        zip.start_file(
            format!("archive/pc/mod/{name}.archive"),
            SimpleFileOptions::default(),
        )
        .expect("archive entry");
        zip.write_all(name.as_bytes()).expect("archive payload");
        zip.finish().expect("archive finish");
        self.json(&[
            "install",
            archive.to_str().expect("archive path"),
            "--path",
            self.game.to_str().expect("game path"),
            "--yes",
        ])
    }

    pub fn profile_list(&self) -> Value {
        self.json(&["profile", "list"])
    }
}
