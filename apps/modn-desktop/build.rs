// Build scripts compile for the host, so `cfg` here names the host.
#[cfg(any(windows, target_os = "linux"))]
const COMMANDS: &[&str] = &["cli_query", "cli_write", "theme", "nxm", "host"];

#[cfg(any(windows, target_os = "linux"))]
fn main() {
    let target = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if ["windows", "linux"].contains(&target.as_str()) {
        tauri_build::try_build(
            tauri_build::Attributes::new()
                .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
        )
        .expect("Tauri build must configure the app");
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
fn main() {}
