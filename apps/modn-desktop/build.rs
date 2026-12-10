// Build scripts compile for the host, so `cfg(windows)` here means a Windows
// host; the Tauri build dependencies exist only there.
#[cfg(windows)]
const COMMANDS: &[&str] = &["cli_query", "cli_write", "theme", "nxm", "host"];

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
