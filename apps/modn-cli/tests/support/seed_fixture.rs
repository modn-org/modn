#![allow(
    dead_code,
    reason = "each integration test module uses a different subset of this fixture"
)]
//! Modn homes that seed and download archives on one PC: a local DHT
//! testnet, iroh endpoints that dial direct local addresses, and catalog
//! records whose only HTTP origin is gone.

use super::catalog::{error, Fixture};
use super::main_bucket::{self, SeededCommand};
use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Output, Stdio};
use std::time::{Duration, Instant};
use zip::write::SimpleFileOptions;

/// A closed local port: the removed HTTP origin of every record.
pub const GONE: &str = "https://127.0.0.1:9/archive.zip";

pub struct Dht {
    _testnet: mainline::Testnet,
    pub bootstrap: String,
}

pub fn dht() -> Dht {
    let testnet = mainline::Testnet::builder(10).build().expect("testnet");
    let bootstrap = testnet.bootstrap.join(",");
    Dht {
        _testnet: testnet,
        bootstrap,
    }
}

/// A ZIP archive larger than the inline limit of the iroh store, so the
/// seeder serves it from the seeded copy on disk.
pub fn archive(folder: &Path, size: usize) -> (PathBuf, String) {
    let path = folder.join("shared.zip");
    let mut payload = vec![0; size];
    blake3::Hasher::new()
        .update(b"seed fixture")
        .finalize_xof()
        .fill(&mut payload);
    let mut zip = zip::ZipWriter::new(fs::File::create(&path).expect("archive"));
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    zip.start_file("Demo/package/plugins/shared.plugin", stored)
        .expect("entry");
    zip.write_all(&payload).expect("payload");
    zip.finish().expect("finish");
    let pin = blake3::hash(&fs::read(&path).expect("bytes"))
        .to_hex()
        .to_string();
    (path, pin)
}

/// One Modn home with the `kit` bucket, whose `shared` release allows
/// redistribution, and the `closed` bucket, whose `private` release does not.
pub struct Home {
    pub fixture: Fixture,
    dht: String,
}

impl Home {
    pub fn new(dht: &Dht, pin: &str) -> Self {
        let fixture = Fixture::new();
        let origin = json!({"sources": [{"kind": "https", "url": GONE}]});
        let mut shared = origin.clone();
        shared["redistributable"] = json!(true);
        fixture.bucket_with("kit", "test-game", "shared", pin, &[], shared);
        fixture.bucket_with("closed", "test-game", "private", pin, &[], origin);
        fixture.register();
        Self {
            fixture,
            dht: dht.bootstrap.clone(),
        }
    }

    pub fn command(&self, args: &[&str]) -> SeededCommand {
        let temp = self.fixture.temp.path();
        let mut command = main_bucket::command(env!("CARGO_BIN_EXE_modn"));
        command
            .arg("--state-dir")
            .arg(&self.fixture.state)
            .env("MODN_GAME_MODULES_DIR", &self.fixture.modules)
            .env("MODN_TEST_PACK_PEER_LOCAL", "1")
            .env("MODN_TEST_DHT_BOOTSTRAP", &self.dht)
            .env("MODN_TEST_DHT_REQUEST_TIMEOUT_MS", "500")
            .env("MODN_TEST_SEED_STOP_FILE", self.stop_file())
            .env("APPDATA", temp.join("appdata"))
            .env("MODN_APPDATA", temp.join("modn-appdata"))
            .stdin(Stdio::null())
            .args(args);
        command
    }

    pub fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().expect("run modn")
    }

    pub fn success(&self, args: &[&str]) -> Value {
        let output = self.run(args);
        assert!(output.status.success(), "{args:?}: {}", error(&output));
        serde_json::from_slice(&output.stdout).expect("JSON output")
    }

    pub fn seed(&self, target: &str, archive: &Path) -> Output {
        let file = archive.to_string_lossy().into_owned();
        self.run(&["--json", "seed", target, "--file", &file, "--yes"])
    }

    pub fn stop_file(&self) -> PathBuf {
        self.fixture.temp.path().join("stop-seeding")
    }

    pub fn seeded_copy(&self, pin: &str) -> PathBuf {
        self.fixture.state.join("seed").join("archives").join(pin)
    }

    pub fn profile(&self) -> &Path {
        &self.fixture.state
    }

    /// Start `modn serve` and wait for its ready line.
    pub fn serve(&self) -> Seeder {
        self.serve_inner(None)
    }

    pub fn serve_with_refresh(&self, millis: u64) -> Seeder {
        self.serve_inner(Some(millis))
    }

    fn serve_inner(&self, refresh: Option<u64>) -> Seeder {
        let _ = fs::remove_file(self.stop_file());
        let mut command = self.command(&["--json", "serve"]);
        if let Some(millis) = refresh {
            command.env("MODN_TEST_SEED_REFRESH_MS", millis.to_string());
        }
        let mut child = command
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn serve");
        let mut line = String::new();
        BufReader::new(child.stdout.take().expect("stdout"))
            .read_line(&mut line)
            .expect("ready line");
        let Ok(ready) = serde_json::from_str::<Value>(&line) else {
            let _ = child.kill();
            let output = child.wait_with_output().expect("serve output");
            panic!("serve printed no ready line: {line:?} {}", error(&output))
        };
        Seeder {
            child: Some(child),
            ready,
            stop: self.stop_file(),
            _command: command,
        }
    }
}

/// A running `modn serve`.
pub struct Seeder {
    child: Option<Child>,
    pub ready: Value,
    stop: PathBuf,
    _command: SeededCommand,
}

impl Seeder {
    pub fn endpoint(&self) -> String {
        self.ready["endpoint"]
            .as_str()
            .expect("endpoint")
            .to_owned()
    }

    /// Ask the seeder to stop, as a signal does, and wait for it to exit.
    pub fn stop(mut self) -> Output {
        fs::write(&self.stop, b"stop").expect("stop file");
        let mut child = self.child.take().expect("running seeder");
        let deadline = Instant::now() + Duration::from_secs(60);
        while child.try_wait().expect("seeder status").is_none() {
            assert!(Instant::now() < deadline, "the seeder did not stop");
            std::thread::sleep(Duration::from_millis(100));
        }
        child.wait_with_output().expect("seeder output")
    }
}

impl Drop for Seeder {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// The download attempts of an install report.
pub fn downloads(report: &Value) -> Vec<(String, String)> {
    report["downloads"]
        .as_array()
        .map(|attempts| {
            attempts
                .iter()
                .map(|attempt| {
                    (
                        attempt["source"].as_str().unwrap_or_default().to_owned(),
                        attempt["outcome"].as_str().unwrap_or_default().to_owned(),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The error code that a `--json` command printed on stderr.
pub fn error_code(output: &Output) -> String {
    let value: Value = serde_json::from_slice(&output.stderr)
        .unwrap_or_else(|_| panic!("error JSON: {}", error(output)));
    value["error"].as_str().expect("error code").to_owned()
}

impl Home {
    /// The number of managed mods.
    pub fn managed(&self) -> usize {
        self.success(&["--json", "list"])
            .as_array()
            .expect("list")
            .len()
    }
}
