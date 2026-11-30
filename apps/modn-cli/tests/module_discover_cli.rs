//! CLI tests for `modn module discover`.

#[path = "support/main_bucket.rs"]
mod main_bucket;
#[path = "support/module_catalog.rs"]
mod module_catalog;

use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use tempfile::TempDir;

const KNOWN: &str = r#"{"schema_version":1,"buckets":{
  "community":{"kind":"git","source":"https://example.invalid/community.git",
    "fingerprint":"0e250ad52a3ba2aa","description":"Community game modules."},
  "plain":{"kind":"zip","source":"https://example.invalid/plain.zip",
    "fingerprint":"2A7E5A370638B878","description":"Mods only."}}}"#;
const CATALOGS: &str = r#"{"schema_version":1,"catalogs":{"community":{"games":["stardew-valley","cyberpunk-2077"]}}}"#;

struct Fixture {
    _temp: TempDir,
    data: PathBuf,
    state: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temp = TempDir::new().expect("fixture");
        let data = temp.path().join("data");
        fs::create_dir_all(&data).expect("data");
        main_bucket::seed(&data);
        let state = temp.path().join("state");
        main_bucket::seed_state(&state);
        Self {
            _temp: temp,
            data,
            state,
        }
    }

    fn main_file(&self, name: &str, text: &str) {
        fs::write(self.state.join("buckets/main").join(name), text).expect("main file");
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(main_bucket::modn_binary())
            .env("LOCALAPPDATA", &self.data)
            .env("APPDATA", &self.data)
            .env("MODN_APPDATA", &self.data)
            .env_remove("MODN_GAME_MODULES_DIR")
            .arg("--state-dir")
            .arg(&self.state)
            .args(args)
            .output()
            .expect("run modn")
    }

    fn json(&self, args: &[&str]) -> Value {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let output = self.run(&all);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).expect("JSON")
    }

    fn registrations(&self) -> usize {
        fs::read_dir(self.state.join("buckets/registrations"))
            .map(Iterator::count)
            .unwrap_or_default()
    }
}

#[test]
fn discover_lists_module_catalogs_and_the_commands_to_trust_them() {
    let fixture = Fixture::new();
    fixture.main_file("known-buckets.json", KNOWN);
    fixture.main_file("module-catalogs.json", CATALOGS);
    let before = fixture.registrations();

    let all = fixture.json(&["module", "discover"]);
    let catalogs = all["catalogs"].as_array().expect("catalogs");
    assert_eq!(catalogs.len(), 1, "{all}");
    let community = &catalogs[0];
    assert_eq!(community["name"], "community");
    assert_eq!(community["fingerprint"], "0E250AD52A3BA2AA");
    assert_eq!(community["registered"], false);
    assert_eq!(community["module_trusted"], false);
    assert_eq!(community["games"][0]["id"], "cyberpunk-2077");
    assert_eq!(community["games"][0]["main_supplies"], true);
    assert_eq!(community["games"][1]["main_supplies"], false);
    assert_eq!(
        community["commands"],
        serde_json::json!([
            "modn bucket sync community",
            "modn bucket trust-modules community --fingerprint 0E250AD52A3BA2AA --yes",
            "modn bucket sync community"
        ])
    );

    let stardew = fixture.json(&["--game", "stardew-valley", "module", "discover"]);
    assert_eq!(stardew["catalogs"].as_array().expect("catalogs").len(), 1);
    let none = fixture.json(&["--game", "balatro", "module", "discover"]);
    assert!(none["catalogs"].as_array().expect("catalogs").is_empty());

    let text = fixture.run(&["module", "discover"]);
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(text.contains("the main module keeps priority"), "{text}");
    assert!(text.contains("Discovery trusts nothing"), "{text}");
    assert_eq!(fixture.registrations(), before);
}

#[test]
fn discover_reports_a_registration_that_does_not_match_main() {
    let fixture = Fixture::new();
    fixture.main_file("known-buckets.json", KNOWN);
    fixture.main_file("module-catalogs.json", CATALOGS);
    let catalog = module_catalog::ModuleCatalog::new("community");
    let synced = fixture.run(&[
        "--json",
        "bucket",
        "sync",
        "community",
        "--source",
        catalog.repo().to_str().expect("repository path"),
        "--revision",
        "HEAD",
    ]);
    assert!(
        synced.status.success(),
        "{}",
        String::from_utf8_lossy(&synced.stderr)
    );
    let trusted = fixture.run(&[
        "--json",
        "bucket",
        "trust-modules",
        "community",
        "--yes",
        "--fingerprint",
        catalog.key_id(),
    ]);
    assert!(
        trusted.status.success(),
        "{}",
        String::from_utf8_lossy(&trusted.stderr)
    );

    let all = fixture.json(&["module", "discover"]);
    let community = &all["catalogs"][0];
    assert_eq!(community["registered"], true, "{all}");
    assert_eq!(community["module_trusted"], false, "{all}");
    let mismatch = community["mismatch"].as_str().expect("mismatch");
    assert!(
        mismatch.contains("https://example.invalid/community.git"),
        "{mismatch}"
    );
    assert!(mismatch.contains("0E250AD52A3BA2AA"), "{mismatch}");
    assert_eq!(
        community["commands"],
        serde_json::json!(["modn bucket list", "modn bucket remove community"])
    );

    let text = fixture.run(&["module", "discover"]);
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(text.contains("mismatch:"), "{text}");
    assert!(!text.contains("modn bucket sync community"), "{text}");
}

#[test]
fn discover_refuses_a_catalog_that_main_does_not_know() {
    let fixture = Fixture::new();
    fixture.main_file("known-buckets.json", KNOWN);
    fixture.main_file(
        "module-catalogs.json",
        r#"{"schema_version":1,"catalogs":{"stranger":{"games":["balatro"]}}}"#,
    );

    let output = fixture.run(&["module", "discover"]);

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("\"stranger\" is not listed in known-buckets.json"),
        "{stderr}"
    );
}

#[test]
fn discover_without_the_file_lists_nothing() {
    let fixture = Fixture::new();
    let output = fixture.run(&["module", "discover"]);
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("main names no module catalogs"));
}
