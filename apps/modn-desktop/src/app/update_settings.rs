use super::setting_file;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

const UPDATES_FILE: &str = "updates.json";

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum UpdateChannel {
    #[default]
    Stable,
    Nightly,
}

impl UpdateChannel {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Nightly => "nightly",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "stable" => Some(Self::Stable),
            "nightly" => Some(Self::Nightly),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct UpdatePreferences {
    pub(crate) channel: UpdateChannel,
    pub(crate) check_on_startup: bool,
}

const UNREADABLE: UpdatePreferences = UpdatePreferences {
    channel: UpdateChannel::Stable,
    check_on_startup: false,
};

impl Default for UpdatePreferences {
    fn default() -> Self {
        Self {
            channel: UpdateChannel::Stable,
            check_on_startup: true,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    channel: UpdateChannel,
    check_on_startup: bool,
}

#[derive(Debug)]
pub(crate) struct UpdateSettings {
    path: Option<PathBuf>,
    preferences: UpdatePreferences,
}

impl UpdateSettings {
    pub(crate) fn load(profile: Option<&Path>) -> Self {
        let path = profile.map(|profile| profile.join(UPDATES_FILE));
        let preferences = path
            .as_deref()
            .filter(|path| path.exists())
            .map(|path| {
                setting_file::read(path).map_or(UNREADABLE, |stored: Stored| UpdatePreferences {
                    channel: stored.channel,
                    check_on_startup: stored.check_on_startup,
                })
            })
            .unwrap_or_default();
        Self { path, preferences }
    }

    pub(crate) const fn preferences(&self) -> UpdatePreferences {
        self.preferences
    }

    pub(crate) fn set(&mut self, preferences: UpdatePreferences) -> io::Result<()> {
        if let Some(path) = self.path.as_deref() {
            setting_file::write(
                path,
                &Stored {
                    channel: preferences.channel,
                    check_on_startup: preferences.check_on_startup,
                },
            )?;
        }
        self.preferences = preferences;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{UpdateChannel, UpdatePreferences, UpdateSettings};
    use std::fs;
    use std::path::PathBuf;

    struct Profile(PathBuf);

    impl Profile {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "modn-desktop-update-settings-{name}-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir(&path).expect("profile");
            Self(path)
        }

        fn load(&self) -> UpdateSettings {
            UpdateSettings::load(Some(&self.0))
        }
    }

    impl Drop for Profile {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn defaults_to_stable_with_startup_checks_enabled() {
        let prefs = Profile::new("default").load().preferences();
        assert_eq!(prefs.channel, UpdateChannel::Stable);
        assert!(prefs.check_on_startup);
        assert_eq!(UpdateChannel::parse("stable"), Some(UpdateChannel::Stable));
        assert_eq!(
            UpdateChannel::parse("nightly"),
            Some(UpdateChannel::Nightly)
        );
        assert_eq!(UpdateChannel::parse("canary"), None);
    }

    #[test]
    fn saved_preferences_survive_a_restart() {
        let profile = Profile::new("restart");
        let next = UpdatePreferences {
            channel: UpdateChannel::Nightly,
            check_on_startup: false,
        };
        profile.load().set(next).expect("save");
        assert_eq!(profile.load().preferences(), next);
    }

    #[test]
    fn a_malformed_file_turns_the_startup_check_off() {
        let profile = Profile::new("malformed");
        fs::write(profile.0.join("updates.json"), b"{\"channel\":\"beta\"}").expect("file");
        let preferences = profile.load().preferences();
        assert_eq!(preferences.channel, UpdateChannel::Stable);
        assert!(!preferences.check_on_startup);
    }

    #[test]
    fn failed_write_keeps_previous_preferences() {
        let profile = Profile::new("failed");
        let mut settings = profile.load();
        fs::create_dir(profile.0.join("updates.json")).expect("blocking folder");
        assert!(
            settings
                .set(UpdatePreferences {
                    channel: UpdateChannel::Nightly,
                    check_on_startup: false,
                })
                .is_err()
        );
        assert_eq!(settings.preferences(), UpdatePreferences::default());
    }
}
