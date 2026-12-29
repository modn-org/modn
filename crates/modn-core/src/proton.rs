use crate::stores;
use anyhow::{bail, Result};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const ROAMING: [&str; 6] = ["pfx", "drive_c", "users", "steamuser", "AppData", "Roaming"];

#[derive(Debug)]
pub(crate) struct SteamGame {
    steamapps: PathBuf,
    app_ids: Vec<String>,
}

impl SteamGame {
    pub(crate) fn locate(game: &Path) -> Option<Self> {
        let game = game.canonicalize().ok()?;
        let folder = game.file_name()?.to_str()?;
        let common = game.parent()?;
        let steamapps = common.parent()?;
        if common.file_name()? != "common" || steamapps.file_name()? != "steamapps" {
            return None;
        }
        let app_ids = stores::steam_app_ids(steamapps, folder);
        (!app_ids.is_empty()).then(|| Self {
            steamapps: steamapps.to_owned(),
            app_ids,
        })
    }

    pub(crate) fn appdata(&self) -> Result<PathBuf> {
        let mut found = Vec::new();
        for app_id in &self.app_ids {
            found.extend(self.roaming(app_id)?);
        }
        match found.as_slice() {
            [roaming] => Ok(roaming.clone()),
            [] => bail!(
                "the game has no Proton prefix yet in {}; start it once through Steam, then try again",
                self.steamapps.join("compatdata").display()
            ),
            _ => bail!(
                "Steam apps {} share this game folder and each has a Proton prefix; Modn cannot choose one",
                self.app_ids.join(", ")
            ),
        }
    }

    fn roaming(&self, app_id: &str) -> Result<Option<PathBuf>> {
        let mut current = self.steamapps.clone();
        for part in ["compatdata", app_id].into_iter().chain(ROAMING) {
            current.push(part);
            match fs::symlink_metadata(&current) {
                Ok(metadata) if metadata.file_type().is_symlink() => bail!(
                    "the Proton prefix must not contain a link: {}",
                    current.display()
                ),
                Ok(metadata) if !metadata.is_dir() => bail!(
                    "the Proton prefix component is not a directory: {}",
                    current.display()
                ),
                Ok(_) => {}
                Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
                Err(error) => return Err(error.into()),
            }
        }
        Ok(Some(current))
    }
}

#[cfg(test)]
#[path = "proton_tests.rs"]
mod tests;
