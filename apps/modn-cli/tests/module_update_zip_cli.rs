//! `modn module update` updates game modules from trusted ZIP catalogs
//! and enforces any followed signer key during the update sync.

#[path = "support/main_bucket.rs"]
mod main_bucket;
#[path = "support/module_catalog.rs"]
mod module_catalog;
#[path = "support/zip_catalog.rs"]
mod zip_catalog;

use minisign::KeyPair;
use modn_core::buckets::{catalog_statement, CatalogPublicKey};
use module_catalog::identity_lua;
use serde_json::{json, Value};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Fixture {
    _root: tempfile::TempDir,
    localappdata: PathBuf,
    appdata: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().expect("disposable fixture root");
        let localappdata = root.path().join("localappdata");
        let appdata = root.path().join("appdata");
        fs::create_dir_all(&localappdata).expect("disposable localappdata");
        fs::create_dir_all(&appdata).expect("disposable appdata");
        main_bucket::seed(&localappdata);
        Self {
            _root: root,
            localappdata,
            appdata,
        }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(main_bucket::modn_binary())
            .env("LOCALAPPDATA", &self.localappdata)
            .env("APPDATA", &self.appdata)
            .env("MODN_APPDATA", &self.appdata)
            .env_remove("MODN_GAME_MODULES_DIR")
            .env_remove("MODN_MAIN_BUCKET_SOURCE")
            .env_remove("MODN_TEST_MAIN_BUCKET_PUBLIC_KEY")
            .args(args)
            .output()
            .expect("run modn")
    }

    fn success(&self, args: &[&str]) -> Value {
        let output = self.run(args);
        assert!(
            output.status.success(),
            "modn {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
            panic!(
                "modn {args:?} did not print JSON ({error}): {}",
                String::from_utf8_lossy(&output.stdout)
            )
        })
    }
}

struct SignedZipCatalog {
    directory: tempfile::TempDir,
    _zip_dir: tempfile::TempDir,
    zip_path: PathBuf,
    pair: KeyPair,
    public: String,
    key_id: String,
}

impl SignedZipCatalog {
    fn new(name: &str) -> Self {
        let directory = tempfile::tempdir().expect("catalog directory");
        let zip_dir = tempfile::tempdir().expect("zip output directory");
        let zip_path = zip_dir.path().join(format!("{name}.zip"));
        fs::write(
            directory.path().join("bucket.json"),
            json!({"schema_version": 2, "name": name, "title": "ZIP fixture"}).to_string(),
        )
        .expect("bucket metadata");
        let (pair, public, key_id) = generate_keypair();
        Self {
            directory,
            _zip_dir: zip_dir,
            zip_path,
            pair,
            public,
            key_id,
        }
    }

    fn write_module(&self, game: &str, version: &str) {
        let module_dir = self.directory.path().join("games").join(game);
        fs::create_dir_all(&module_dir).expect("game module directory");
        fs::write(
            module_dir.join("module.json"),
            json!({
                "game_id": game,
                "version": version,
                "api_version": 3,
                "entrypoint": "module.lua",
            })
            .to_string(),
        )
        .expect("module manifest");
        fs::write(module_dir.join("module.lua"), identity_lua(game)).expect("module Lua");
    }

    fn change_signer(&mut self) {
        (self.pair, self.public, self.key_id) = generate_keypair();
    }

    fn sign_and_pack(&self) -> &Path {
        for stale in ["catalog.sig", "catalog.pub"] {
            let _ = fs::remove_file(self.directory.path().join(stale));
        }
        let staging = tempfile::tempdir().expect("signed catalog staging");
        zip_catalog::copy_catalog(self.directory.path(), staging.path());
        let statement = catalog_statement(staging.path()).expect("catalog statement");
        let signature = minisign::sign(
            Some(&self.pair.pk),
            &self.pair.sk,
            Cursor::new(statement.as_bytes()),
            Some("zip catalog test"),
            Some("zip catalog test signature"),
        )
        .expect("catalog signature")
        .into_string();
        fs::write(self.directory.path().join("catalog.pub"), &self.public).expect("public key");
        fs::write(self.directory.path().join("catalog.sig"), signature).expect("signature");
        zip_catalog::pack(self.directory.path(), &self.zip_path);
        &self.zip_path
    }

    fn public_key_line(&self) -> &str {
        self.public
            .lines()
            .find(|line| line.starts_with("RW"))
            .expect("public key line")
    }
}

fn generate_keypair() -> (KeyPair, String, String) {
    let pair = KeyPair::generate_unencrypted_keypair().expect("fixture signing key");
    let public = pair.pk.to_box().expect("public key").into_string();
    let key_id = CatalogPublicKey::parse(&public)
        .expect("catalog public key")
        .key_id()
        .to_string();
    (pair, public, key_id)
}

#[test]
fn module_update_updates_a_trusted_zip_catalog_with_clean_json() {
    let fixture = Fixture::new();
    let catalog = SignedZipCatalog::new("third");
    catalog.write_module("fixture-game", "1.0.0");
    let zip = catalog
        .sign_and_pack()
        .to_str()
        .expect("zip path")
        .to_owned();

    fixture.success(&["--json", "bucket", "sync", "third", "--source", &zip]);
    fixture.success(&[
        "--json",
        "bucket",
        "trust-modules",
        "third",
        "--yes",
        "--fingerprint",
        &catalog.key_id,
    ]);

    catalog.write_module("fixture-game", "2.0.0");
    catalog.sign_and_pack();

    let updated = fixture.success(&["--json", "module", "update", "fixture-game"]);
    assert_eq!(updated["game_id"], "fixture-game");
    assert_eq!(updated["from"], "1.0.0");
    assert_eq!(updated["to"], "2.0.0");
    assert_eq!(updated["outcome"], "imported");
}

#[test]
fn module_update_enforces_followed_key_on_signer_mismatch() {
    let fixture = Fixture::new();
    let mut catalog = SignedZipCatalog::new("third");
    catalog.write_module("fixture-game", "1.0.0");
    let zip = catalog
        .sign_and_pack()
        .to_str()
        .expect("zip path")
        .to_owned();
    let followed_key = catalog.public_key_line().to_owned();

    fixture.success(&[
        "--json",
        "bucket",
        "sync",
        "third",
        "--key",
        &followed_key,
        "--source",
        &zip,
    ]);
    fixture.success(&[
        "--json",
        "bucket",
        "trust-modules",
        "third",
        "--yes",
        "--fingerprint",
        &catalog.key_id,
    ]);

    catalog.change_signer();
    catalog.write_module("fixture-game", "2.0.0");
    catalog.sign_and_pack();

    let refused = fixture.run(&["--json", "module", "update", "fixture-game"]);
    assert!(!refused.status.success(), "signer mismatch must be refused");
    assert!(
        refused.stdout.is_empty(),
        "refused --json update must not write partial stdout: {}",
        String::from_utf8_lossy(&refused.stdout)
    );
    let message = String::from_utf8_lossy(&refused.stderr);
    let payload: Value = serde_json::from_str(&message).unwrap_or_else(|error| {
        panic!("expected JSON error on stderr ({error}): {message}");
    });
    assert_eq!(payload["error"], "BUCKET_FINGERPRINT_MISMATCH", "{message}");
    assert!(
        payload["message"]
            .as_str()
            .is_some_and(|text| text.contains("but you follow key")),
        "{message}"
    );
}
