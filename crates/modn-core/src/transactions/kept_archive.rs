use crate::acquisition::LocalLabel;
use crate::history::archive_cache_for_state_root;
use crate::state::Store;
use crate::transactions::CatalogRelease;
use anyhow::Result;
use std::path::Path;

impl Store {
    pub(super) fn keep_archive(
        &self,
        archive: &Path,
        blake3: &str,
        release: Option<&CatalogRelease>,
        game_id: Option<&str>,
    ) -> Result<()> {
        let recorded_game = self.history.as_ref().map(|context| &*context.game_id);
        let standalone = self
            .history
            .as_ref()
            .and_then(|context| context.standalone.as_ref());
        let stem = archive.file_stem().unwrap_or_default().to_string_lossy();
        let label = match release {
            Some(release) => LocalLabel {
                game_id: &release.reference.game_id,
                mod_id: &release.reference.mod_id,
                version: release.version.as_deref(),
                package: Some(release.reference.to_string()),
            },
            None => LocalLabel {
                game_id: game_id.or(recorded_game).unwrap_or_default(),
                mod_id: standalone.map_or(&*stem, |package| &package.mod_id),
                version: standalone.and_then(|package| package.version.as_deref()),
                package: None,
            },
        };
        archive_cache_for_state_root(&self.state_root).keep_local(
            archive,
            blake3,
            &label,
            &self.control,
        )
    }
}

#[cfg(test)]
mod tests;
