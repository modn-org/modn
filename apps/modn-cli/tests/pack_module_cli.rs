//! A published pack can carry a game module. Import adds it to the module
//! registry only after `--trust-modules`, keeps the official `main` module,
//! and rolls the module back when the package install fails.

#[path = "support/catalog.rs"]
mod catalog;
#[path = "support/github_mock.rs"]
mod github_mock;
#[path = "support/main_bucket.rs"]
mod main_bucket;
#[path = "support/pack_publish.rs"]
mod pack_publish;

use catalog::error;
use minisign::{PublicKey, SecretKey, SecretKeyBox};
use pack_publish::{
    import, install_base, keygen, managed, publish, replace_asset, run, setup, text,
    uninstall_base, Setup,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::io::Cursor;
use std::path::Path;

/// Register the fixture module of `test-game` at `version` as a local release.
fn register_module(setup: &Setup, version: &str) {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/test-game");
    let source = setup.fixture.temp.path().join(format!("module-{version}"));
    fs::create_dir_all(&source).expect("module source");
    fs::copy(fixture.join("main.lua"), source.join("main.lua")).expect("entrypoint");
    let mut manifest: Value =
        serde_json::from_slice(&fs::read(fixture.join("module.json")).expect("manifest"))
            .expect("JSON");
    manifest["version"] = json!(version);
    fs::write(
        source.join("module.json"),
        serde_json::to_vec(&manifest).expect("JSON"),
    )
    .expect("manifest");
    let output = run(
        setup,
        &["--json", "module", "register", &text(&source), "--trust"],
    );
    assert!(output.status.success(), "{}", error(&output));
}

/// The retained releases as `game version`, with the signer of each.
fn modules(setup: &Setup) -> Vec<(String, Value)> {
    let output = run(setup, &["--json", "module", "list"]);
    assert!(output.status.success(), "{}", error(&output));
    let list: Value = serde_json::from_slice(&output.stdout).expect("JSON");
    let entries = list
        .as_array()
        .or_else(|| list["releases"].as_array())
        .cloned()
        .unwrap_or_default();
    entries
        .iter()
        .map(|entry| {
            (
                format!(
                    "{} {}",
                    entry["module"]["game_id"].as_str().expect("game"),
                    entry["module"]["version"].as_str().expect("version")
                ),
                entry["source"]["signer_key_id"].clone(),
            )
        })
        .collect()
}

/// Publish `base` with the registered module, then remove both locally.
fn publish_with_module(setup: &Setup) {
    let key = keygen(setup, "author");
    register_module(setup, "0.2.0");
    install_base(setup);
    let output = publish(setup, &key, "v1", &["--include-module", "--yes"]);
    assert!(output.status.success(), "{}", error(&output));
    let published: Value = serde_json::from_slice(&output.stdout).expect("JSON");
    assert_eq!(published["module"]["version"], "0.2.0");
    let assets = setup.mock.assets("o/r@v1");
    assert!(assets.contains(&"module.json".to_owned()), "{assets:?}");
    assert!(assets.contains(&"module-main.lua".to_owned()), "{assets:?}");
    uninstall_base(setup);
    let removed = run(setup, &["--json", "module", "remove", "test-game"]);
    assert!(removed.status.success(), "{}", error(&removed));
    assert!(modules(setup).is_empty());
}

#[test]
fn a_pack_module_imports_only_after_explicit_trust() {
    let setup = setup();
    publish_with_module(&setup);

    let refused = import(&setup, "v1", &[]);
    assert!(!refused.status.success());
    assert!(
        error(&refused).contains("APPROVAL_REQUIRED")
            && error(&refused).contains("--trust-modules"),
        "{}",
        error(&refused)
    );
    assert!(modules(&setup).is_empty());
    assert_eq!(managed(&setup), 0);

    let trusted = import(&setup, "v1", &["--trust-modules"]);
    assert!(trusted.status.success(), "{}", error(&trusted));
    let retained = modules(&setup);
    assert_eq!(retained.len(), 1, "{retained:?}");
    assert_eq!(retained[0].0, "test-game 0.2.0");
    assert!(retained[0].1.is_string(), "the pack signer is recorded");
    assert_eq!(managed(&setup), 1);
}

#[test]
fn a_failed_install_rolls_the_pack_module_back() {
    let setup = setup();
    publish_with_module(&setup);
    replace_asset(
        &setup,
        "o/r@v1",
        "base-1.0.zip",
        Some(b"not the archive".to_vec()),
    );

    let failed = import(&setup, "v1", &["--trust-modules"]);
    assert!(!failed.status.success());
    assert!(modules(&setup).is_empty(), "{:?}", modules(&setup));
    assert_eq!(managed(&setup), 0);
}

#[test]
fn an_unsigned_pack_cannot_supply_a_module() {
    let setup = setup();
    publish_with_module(&setup);
    replace_asset(&setup, "o/r@v1", "pack.json.minisig", None);

    let refused = import(&setup, "v1", &["--allow-unsigned", "--trust-modules"]);
    assert!(!refused.status.success());
    assert!(
        error(&refused).contains("PACK_SIGNATURE_INVALID"),
        "{}",
        error(&refused)
    );
    assert!(modules(&setup).is_empty());
}

#[test]
fn the_official_main_module_keeps_priority_over_a_pack_module() {
    let setup = setup();
    let key = keygen(&setup, "author");
    let manifest =
        br#"{"game_id":"balatro","version":"99.0.0","api_version":3,"entrypoint":"module.lua"}"#;
    let script = b"return {}";
    let mut hasher = blake3::Hasher::new();
    hasher.update(manifest);
    hasher.update(script);
    let pack = json!({
        "schema_version": 1,
        "game": "balatro",
        "packages": [{"bucket": "kit", "mod": "base", "version": "1.0", "blake3": "0".repeat(64)}],
        "module": {
            "version": "99.0.0",
            "blake3": hasher.finalize().to_hex().to_string(),
            "entrypoint": "module.lua",
        },
    })
    .to_string();
    let secret_text = fs::read_to_string(&key).expect("secret key");
    let secret = SecretKey::from_unencrypted_box(
        SecretKeyBox::from_string(&secret_text).expect("secret box"),
    )
    .expect("secret key");
    let public = PublicKey::from_secret_key(&secret).expect("public key");
    let signature = minisign::sign(
        Some(&public),
        &secret,
        Cursor::new(pack.as_bytes()),
        None,
        None,
    )
    .expect("signature")
    .into_string();
    let public_text = fs::read(key.with_extension("pub")).expect("public key file");
    let assets = BTreeMap::from([
        ("pack.json".to_owned(), pack.into_bytes()),
        ("pack.json.minisig".to_owned(), signature.into_bytes()),
        ("pack.pub".to_owned(), public_text),
        ("module.json".to_owned(), manifest.to_vec()),
        ("module-module.lua".to_owned(), script.to_vec()),
    ]);
    setup
        .mock
        .releases
        .lock()
        .expect("releases")
        .insert("o/r@v1".to_owned(), assets);

    let output = import(&setup, "v1", &["--trust-modules"]);
    assert!(
        error(&output).contains("official module of balatro"),
        "{}",
        error(&output)
    );
    assert!(
        modules(&setup)
            .iter()
            .all(|(module, _)| !module.starts_with("balatro")),
        "{:?}",
        modules(&setup)
    );
}
