//! The main window, built from `tauri.conf.json` at startup.
//!
//! The configuration sets `create: false`, so Tauri does not open the window
//! itself. A verification build may then place it off-screen and inactive.

use tauri::{App, WebviewWindowBuilder};

/// Build the configured main window.
pub(super) fn create(app: &App) -> tauri::Result<()> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == "main")
        .cloned()
        .ok_or(tauri::Error::WindowNotFound)?;
    let builder = WebviewWindowBuilder::from_config(app.handle(), &config)?;
    if offscreen() {
        let window = builder.focused(false).skip_taskbar(true).build()?;
        window.set_position(tauri::PhysicalPosition::new(-32000, -32000))?;
    } else {
        builder.build()?;
    }
    Ok(())
}

/// In a verification build, `MODN_VERIFY_OFFSCREEN=1` opens the window
/// off-screen, without activation and without a taskbar button, so the
/// verifier never takes the user's foreground or focus.
#[cfg(feature = "verification")]
fn offscreen() -> bool {
    std::env::var_os("MODN_VERIFY_OFFSCREEN").is_some_and(|value| value == "1")
}

#[cfg(not(feature = "verification"))]
fn offscreen() -> bool {
    false
}
