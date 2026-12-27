use std::fs;
use std::path::Path;

#[path = "../theme_assets.rs"]
mod theme_assets_test;
#[path = "../ui_assets.rs"]
mod ui_assets;
#[path = "../ui_contrast.rs"]
mod ui_contrast;
#[path = "../ui_details.rs"]
mod ui_details;
#[path = "../ui_home.rs"]
mod ui_home;
#[path = "../ui_hooks.rs"]
mod ui_hooks;
#[path = "../ui_layers.rs"]
mod ui_layers;
#[path = "../ui_library.rs"]
mod ui_library;
#[path = "../ui_node.rs"]
mod ui_node;
#[path = "../ui_paths.rs"]
mod ui_paths;
#[path = "../ui_progress.rs"]
mod ui_progress;
#[path = "../ui_prompt_layer.rs"]
mod ui_prompt_layer;
#[path = "../ui_router.rs"]
mod ui_router;
#[path = "../ui_theme.rs"]
mod ui_theme;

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
