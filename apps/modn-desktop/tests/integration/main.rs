#![allow(
    clippy::duplicate_mod,
    reason = "shared test fixtures are included by each test module"
)]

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
#[path = "../ui_router.rs"]
mod ui_router;
#[path = "../ui_theme.rs"]
mod ui_theme;
