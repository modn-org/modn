// Build scripts compile for the host, so `cfg(windows)` here means a Windows
// host; the Tauri build dependencies exist only there.
#[cfg(windows)]
const COMMANDS: &[&str] = &[
    "list_games",
    "list_installations",
    "list_packages",
    "catalog",
    "pick_archive",
    "pick_pack",
    "import_pack",
    "install_archive",
    "uninstall",
    "install_mod",
    "plan_install",
    "load_media",
    "set_pin",
    "recover",
    "collection_suggestion",
    "list_collections",
    "featured_collection",
    "decline_collection",
    "install_collection",
    "update",
    "history",
    "undo",
    "detect_games",
    "activate_game",
    "add_game",
    "remove_game",
    "play",
    "diagnostics",
    "copy_diagnostics",
    "open_log_folder",
    "cancel_run",
    "list_themes",
    "resolve_theme",
    "select_theme",
    "reset_theme",
    "import_theme",
    "set_appearance",
    "take_nxm_links",
    "resolve_nxm",
    "dismiss_nxm",
    "fomod_installer",
    "install_fomod",
    "adopt_catalog",
    "nxm_handler_status",
    "set_nxm_handler",
];

#[cfg(windows)]
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").ok().as_deref() == Some("windows") {
        tauri_build::try_build(
            tauri_build::Attributes::new()
                .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
        )
        .expect("Tauri build must configure the Windows app");
    }
}

#[cfg(not(windows))]
fn main() {}
