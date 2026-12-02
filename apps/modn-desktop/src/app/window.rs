//! The main window, built from `tauri.conf.json` at startup.
//!
//! The configuration sets `create: false`, so Tauri does not open the window
//! itself. A verification build may then place it off-screen and inactive.

use super::appearance::AppearanceMode;
use tauri::{App, WebviewWindowBuilder};

/// Build the configured main window.
pub(super) fn create(app: &App, appearance: AppearanceMode) -> tauri::Result<()> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == "main")
        .cloned()
        .ok_or(tauri::Error::WindowNotFound)?;
    let builder = WebviewWindowBuilder::from_config(app.handle(), &config)?
        .theme(appearance.theme())
        .background_color(appearance.surface())
        .initialization_script(boot_script(appearance));
    if offscreen() {
        let window = builder.focused(false).skip_taskbar(true).build()?;
        window.set_position(tauri::PhysicalPosition::new(-32000, -32000))?;
    } else {
        builder.build()?;
    }
    Ok(())
}

fn boot_script(appearance: AppearanceMode) -> String {
    format!(
        "window.__MODN_APPEARANCE__ = \"{}\";\nwindow.__MODN_THEME__ = \"{}\";",
        appearance.as_str(),
        appearance.resolved_theme()
    )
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

#[cfg(test)]
mod tests {
    use super::boot_script;
    use crate::app::appearance::AppearanceMode;

    #[test]
    fn the_boot_script_names_the_saved_preference_and_its_resolved_theme() {
        assert_eq!(
            boot_script(AppearanceMode::Dark),
            "window.__MODN_APPEARANCE__ = \"dark\";\nwindow.__MODN_THEME__ = \"dark\";"
        );
        assert_eq!(
            boot_script(AppearanceMode::Light),
            "window.__MODN_APPEARANCE__ = \"light\";\nwindow.__MODN_THEME__ = \"light\";"
        );
    }

    #[test]
    fn the_system_preference_resolves_to_one_concrete_theme() {
        let script = boot_script(AppearanceMode::System);
        assert!(script.contains("window.__MODN_APPEARANCE__ = \"system\";"));
        assert!(
            script.contains("window.__MODN_THEME__ = \"dark\";")
                || script.contains("window.__MODN_THEME__ = \"light\";")
        );
    }
}
