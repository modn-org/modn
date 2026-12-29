use super::standing::{path_key, Standing};
use crate::planning::InstallPlan;
use crate::profile_priority;
use crate::state::Store;
use anyhow::Result;
use std::collections::BTreeSet;
use std::path::Path;

/// What an update does to each file, as root-relative destinations.
///
/// A path that the old release won and the new release only claims is in both
/// `claimed` and `restored`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct UpdateChanges {
    /// Files that the update writes where Modn has no file.
    pub added: Vec<String>,
    /// Files that the update writes over a managed file.
    pub replaced: Vec<String>,
    /// Files that the update deletes.
    pub removed: Vec<String>,
    /// Files of the old release that change back to the next package's bytes.
    pub restored: Vec<String>,
    /// Files that the new release claims and does not write, because another
    /// package wins the path or the updated package is not active.
    pub claimed: Vec<String>,
}

impl Store {
    /// Predict the file changes when `plan` replaces package `package_id`.
    ///
    /// # Errors
    ///
    /// Returns an error when the installation or its records cannot be read.
    pub fn update_changes(
        &self,
        game: &Path,
        package_id: &str,
        plan: &InstallPlan,
    ) -> Result<UpdateChanges> {
        let game = self.transaction_root(game)?;
        let standing = Standing::of(self, &game, package_id)?;
        let won = self
            .installed(&game)?
            .into_iter()
            .find(|package| package.id == package_id)
            .map(|package| package.files)
            .unwrap_or_default();
        let on_disk: BTreeSet<String> = won
            .iter()
            .map(|file| path_key(&file.root, &file.destination))
            .chain(
                plan.overrides
                    .iter()
                    .map(|entry| path_key(&entry.root, &entry.destination)),
            )
            .collect();
        let mut changes = UpdateChanges::default();
        for operation in &plan.operations {
            let list = if !standing.writes(&operation.root, &operation.destination) {
                &mut changes.claimed
            } else if on_disk.contains(&path_key(&operation.root, &operation.destination)) {
                &mut changes.replaced
            } else {
                &mut changes.added
            };
            list.push(operation.destination.clone());
        }
        let written = standing.written_paths(plan);
        for file in won {
            if written.contains(&path_key(&file.root, &file.destination)) {
                continue;
            }
            let returns = profile_priority::active_path_claims(
                &self.connection,
                &game.to_string_lossy(),
                &file.root,
                &super::ownership_key(&file.destination),
            )?
            .iter()
            .any(|claim| claim.package_id != package_id);
            if returns {
                changes.restored.push(file.destination);
            } else {
                changes.removed.push(file.destination);
            }
        }
        Ok(changes)
    }
}
