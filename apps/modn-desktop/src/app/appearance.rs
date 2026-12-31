use super::setting_file;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};
use tauri::Theme;
use tauri::window::Color;
use windows_registry::CURRENT_USER;

const APPEARANCE_FILE: &str = "appearance.json";
const PERSONALIZE_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const DARK_MODE_VALUE: &str = "AppsUseLightTheme";
const LIGHT_SURFACE: Color = Color(255, 255, 255, 255);
const DARK_SURFACE: Color = Color(15, 22, 20, 255);

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum AppearanceMode {
    System,
    Light,
    #[default]
    Dark,
}

impl AppearanceMode {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "system" => Some(Self::System),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }

    pub(crate) const fn theme(self) -> Option<Theme> {
        match self {
            Self::System => None,
            Self::Light => Some(Theme::Light),
            Self::Dark => Some(Theme::Dark),
        }
    }

    fn resolved_dark(self) -> bool {
        match self {
            Self::System => system_is_dark(),
            Self::Light => false,
            Self::Dark => true,
        }
    }

    pub(crate) fn surface(self) -> Color {
        surface_for(self.resolved_dark())
    }

    pub(crate) fn resolved_theme(self) -> &'static str {
        if self.resolved_dark() {
            "dark"
        } else {
            "light"
        }
    }
}

fn surface_for(dark: bool) -> Color {
    if dark { DARK_SURFACE } else { LIGHT_SURFACE }
}

// Windows stores 0 in AppsUseLightTheme when the app theme is dark.
fn system_is_dark() -> bool {
    CURRENT_USER
        .open(PERSONALIZE_KEY)
        .ok()
        .and_then(|key| key.get_u32(DARK_MODE_VALUE).ok())
        .is_some_and(|value| value == 0)
}

#[derive(Debug)]
pub(crate) struct Appearance {
    path: Option<PathBuf>,
    mode: AppearanceMode,
}

impl Appearance {
    pub(crate) fn load(profile: Option<&Path>) -> Self {
        let path = profile.map(|profile| profile.join(APPEARANCE_FILE));
        let mode = path
            .as_deref()
            .and_then(setting_file::read)
            .map(|stored: Stored| stored.appearance)
            .unwrap_or_default();
        Self { path, mode }
    }

    pub(crate) const fn mode(&self) -> AppearanceMode {
        self.mode
    }

    pub(crate) fn set(&mut self, mode: AppearanceMode) -> io::Result<()> {
        self.store(mode)?;
        self.mode = mode;
        Ok(())
    }

    fn store(&self, mode: AppearanceMode) -> io::Result<()> {
        let Some(path) = self.path.as_deref() else {
            return Ok(());
        };
        setting_file::write(path, &Stored { appearance: mode })
    }
}

#[derive(Deserialize, Serialize)]
struct Stored {
    appearance: AppearanceMode,
}

#[cfg(test)]
mod tests {
    use super::{Appearance, AppearanceMode, DARK_SURFACE, LIGHT_SURFACE, surface_for};
    use std::fs;
    use std::path::{Path, PathBuf};
    use tauri::Theme;

    struct Profile {
        path: PathBuf,
    }

    impl Profile {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "modn-desktop-appearance-{name}-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for Profile {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn every_mode_parses_from_its_stored_name() {
        for mode in [
            AppearanceMode::System,
            AppearanceMode::Light,
            AppearanceMode::Dark,
        ] {
            assert_eq!(AppearanceMode::parse(mode.as_str()), Some(mode));
        }
        assert_eq!(AppearanceMode::parse("sepia"), None);
        assert_eq!(AppearanceMode::parse("Dark"), None);
    }

    #[test]
    fn a_new_profile_is_dark() {
        let profile = Profile::new("default");
        assert_eq!(
            Appearance::load(Some(profile.path())).mode(),
            AppearanceMode::Dark
        );
        assert_eq!(Appearance::load(None).mode(), AppearanceMode::Dark);
    }

    #[test]
    fn a_saved_mode_loads_after_a_restart() {
        let profile = Profile::new("restart");
        let mut appearance = Appearance::load(Some(profile.path()));
        appearance.set(AppearanceMode::Dark).expect("save dark");
        assert_eq!(
            Appearance::load(Some(profile.path())).mode(),
            AppearanceMode::Dark
        );

        appearance.set(AppearanceMode::Light).expect("save light");
        assert_eq!(
            Appearance::load(Some(profile.path())).mode(),
            AppearanceMode::Light
        );
    }

    #[test]
    fn a_mode_without_a_profile_stays_in_memory() {
        let mut appearance = Appearance::load(None);
        appearance.set(AppearanceMode::Dark).expect("save");
        assert_eq!(appearance.mode(), AppearanceMode::Dark);
    }

    #[test]
    fn malformed_storage_falls_back_to_dark() {
        let profile = Profile::new("malformed");
        fs::create_dir_all(profile.path()).expect("profile");
        fs::write(
            profile.path().join("appearance.json"),
            b"{\"appearance\":\"sepia\"}",
        )
        .expect("malformed file");
        assert_eq!(
            Appearance::load(Some(profile.path())).mode(),
            AppearanceMode::Dark
        );
    }

    #[test]
    fn a_stored_system_choice_stays() {
        let profile = Profile::new("stored-system");
        let mut appearance = Appearance::load(Some(profile.path()));
        appearance.set(AppearanceMode::System).expect("save system");
        assert_eq!(
            Appearance::load(Some(profile.path())).mode(),
            AppearanceMode::System
        );
    }

    #[test]
    fn a_failed_write_keeps_the_previous_mode() {
        let profile = Profile::new("failed");
        fs::create_dir_all(profile.path()).expect("profile");
        fs::create_dir_all(profile.path().join("appearance.json")).expect("blocking folder");
        let mut appearance = Appearance::load(Some(profile.path()));
        assert!(appearance.set(AppearanceMode::Light).is_err());
        assert_eq!(appearance.mode(), AppearanceMode::Dark);
    }

    #[test]
    fn a_saved_mode_round_trips_through_the_public_value() {
        let profile = Profile::new("round-trip");
        let mut appearance = Appearance::load(Some(profile.path()));
        appearance.set(AppearanceMode::Dark).expect("save");
        let json: serde_json::Value = serde_json::from_slice(
            &fs::read(profile.path().join("appearance.json")).expect("file"),
        )
        .expect("json");
        assert_eq!(json["appearance"], "dark");
    }

    #[test]
    fn explicit_modes_select_the_native_theme_and_surface() {
        assert_eq!(AppearanceMode::Light.theme(), Some(Theme::Light));
        assert_eq!(AppearanceMode::Dark.theme(), Some(Theme::Dark));
        assert_eq!(AppearanceMode::System.theme(), None);
        assert_eq!(surface_for(false), LIGHT_SURFACE);
        assert_eq!(surface_for(true), DARK_SURFACE);
    }

    #[test]
    fn the_dark_surface_matches_the_stylesheet_token() {
        let tokens =
            fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/css/tokens.css"))
                .expect("tokens");
        let dark = tokens
            .split("[data-theme=\"dark\"]")
            .nth(1)
            .expect("dark tokens");
        let expected = format!(
            "--modn-color-surface: #{:02x}{:02x}{:02x};",
            DARK_SURFACE.0, DARK_SURFACE.1, DARK_SURFACE.2
        );
        assert!(dark.contains(&expected), "dark tokens are {dark:.120}");
    }
}
