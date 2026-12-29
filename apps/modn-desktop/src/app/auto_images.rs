use super::setting_file;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

const IMAGES_FILE: &str = "images.json";

#[derive(Debug)]
pub(crate) struct AutoImages {
    path: Option<PathBuf>,
    enabled: bool,
}

#[derive(Deserialize, Serialize)]
struct Stored {
    automatic: bool,
}

impl AutoImages {
    pub(crate) fn load(profile: Option<&Path>) -> Self {
        let path = profile.map(|profile| profile.join(IMAGES_FILE));
        let enabled = match path.as_deref() {
            Some(path) if !matches!(path.try_exists(), Ok(false)) => {
                setting_file::read(path).is_some_and(|stored: Stored| stored.automatic)
            }
            _ => true,
        };
        Self { path, enabled }
    }

    pub(crate) const fn enabled(&self) -> bool {
        self.enabled
    }

    pub(crate) fn set(&mut self, enabled: bool) -> io::Result<()> {
        if let Some(path) = self.path.as_deref() {
            setting_file::write(path, &Stored { automatic: enabled })?;
        }
        self.enabled = enabled;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::AutoImages;
    use std::fs;
    use std::path::PathBuf;

    struct Profile(PathBuf);

    impl Profile {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "modn-desktop-auto-images-{name}-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir(&path).expect("profile");
            Self(path)
        }

        fn load(&self) -> AutoImages {
            AutoImages::load(Some(&self.0))
        }
    }

    impl Drop for Profile {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn automatic_images_start_on() {
        assert!(Profile::new("default").load().enabled());
        assert!(AutoImages::load(None).enabled());
    }

    #[test]
    fn the_choice_survives_a_restart() {
        let profile = Profile::new("restart");
        profile.load().set(false).expect("turn off");
        assert!(!profile.load().enabled());
        profile.load().set(true).expect("turn on");
        assert!(profile.load().enabled());
    }

    #[test]
    fn an_unreadable_choice_downloads_nothing() {
        let profile = Profile::new("malformed");
        fs::write(profile.0.join("images.json"), b"{\"automatic\":\"no\"}").expect("file");
        assert!(!profile.load().enabled());
    }

    #[test]
    fn a_failed_write_keeps_the_previous_choice() {
        let profile = Profile::new("failed");
        let mut images = profile.load();
        fs::create_dir(profile.0.join("images.json")).expect("blocking folder");
        assert!(images.set(false).is_err());
        assert!(images.enabled());
    }
}
