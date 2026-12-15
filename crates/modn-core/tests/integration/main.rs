#![expect(
    clippy::duplicate_mod,
    reason = "shared test fixtures are included by each test module"
)]

use std::fs;
use std::path::Path;

#[path = "../archive_plan.rs"]
mod archive_plan;
#[path = "../asset_inspection.rs"]
mod asset_inspection;
#[path = "../bucket_followed_sync.rs"]
mod bucket_followed_sync;
#[path = "../bucket_module_trust.rs"]
mod bucket_module_trust;
#[path = "../bucket_module_trust_layout.rs"]
mod bucket_module_trust_layout;
#[path = "../bucket_releases.rs"]
mod bucket_releases;
#[path = "../content_root.rs"]
mod content_root;
#[path = "../discovery.rs"]
mod discovery;
#[path = "../game_modules.rs"]
mod game_modules;
#[path = "../inventory.rs"]
mod inventory;
#[path = "../lua_policy_scan.rs"]
mod lua_policy_scan;
#[path = "../milestone8_gate.rs"]
mod milestone8_gate;
#[path = "../module_activation_recovery.rs"]
mod module_activation_recovery;
#[path = "../module_activation_repair.rs"]
mod module_activation_repair;
#[path = "../module_commit_recovery.rs"]
mod module_commit_recovery;
#[path = "../module_min_version.rs"]
mod module_min_version;
#[path = "../module_registry.rs"]
mod module_registry;
#[path = "../module_releases.rs"]
mod module_releases;
#[path = "../module_rotation_trust.rs"]
mod module_rotation_trust;
#[path = "../module_selection.rs"]
mod module_selection;
#[path = "../module_source_trust.rs"]
mod module_source_trust;
#[path = "../module_sources.rs"]
mod module_sources;
#[path = "../official_theme_layout.rs"]
mod official_theme_layout;
#[path = "../omitted_script_plan.rs"]
mod omitted_script_plan;
#[path = "../read_only_capabilities.rs"]
mod read_only_capabilities;
#[path = "../scan.rs"]
mod scan;
#[path = "../skyrim_module.rs"]
mod skyrim_module;
#[path = "../status_names.rs"]
mod status_names;
#[path = "../update_preview.rs"]
mod update_preview;

#[test]
fn every_top_level_test_file_is_registered() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let harness = fs::read_to_string(tests.join("integration/main.rs")).expect("harness");
    let manifest = fs::read_to_string(tests.join("../Cargo.toml")).expect("manifest");
    let mut unregistered = Vec::new();
    for entry in fs::read_dir(&tests).expect("tests directory") {
        let path = entry.expect("tests entry").path();
        if !path.is_file() || path.extension().is_none_or(|ext| ext != "rs") {
            continue;
        }
        let stem = path
            .file_stem()
            .expect("test file name")
            .to_string_lossy()
            .into_owned();
        let registered = harness.contains(&format!("../{stem}.rs"))
            || manifest.contains(&format!("name = \"{stem}\""));
        if !registered {
            unregistered.push(stem);
        }
    }
    assert!(
        unregistered.is_empty(),
        "test files registered in neither the harness nor Cargo.toml: {unregistered:?}"
    );
}
