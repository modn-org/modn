use super::appearance::AppearanceMode;
use crate::backend::LaunchProfile;
use tauri::{App, WebviewWindowBuilder};

pub(super) fn create(
    app: &App,
    appearance: AppearanceMode,
    launch_profile: LaunchProfile,
) -> tauri::Result<()> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == "main")
        .cloned()
        .ok_or(tauri::Error::WindowNotFound)?;
    let builder = WebviewWindowBuilder::from_config(app.handle(), &config)?
        .title(launch_profile.window_title())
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
