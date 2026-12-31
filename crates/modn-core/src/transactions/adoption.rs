use super::controlled_io::digest_file;
use super::journal::{lock_store, ManagedPackage, Roots};
use super::validation::{validate_ownership, validate_plan, ExistingTargets};
use crate::archive::inspect;
use crate::error::coded;
use crate::planning::{preview, PlanRequest, PreviewMode};
use crate::state::Store;
use anyhow::{bail, Context, Result};
use std::fs;
use std::path::Path;
use tempfile::Builder;

/// Independent authorization to record ownership of existing, matching files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum AdoptionApproval {
    /// Do not record any ownership.
    Denied,
    /// The caller explicitly acknowledged adoption of the reviewed archive.
    Acknowledged,
}

impl Store {
    /// Adopt matching manual files without writing game bytes.
    ///
    /// The caller must supply the archive digest from its reviewed preview.
    /// The current game module selects files again under the manager lock.
    /// Every target must match its selected archive member by size and BLAKE3 digest.
    /// The atomic ownership commit records archive provenance and individual files.
    /// This API never claims a directory or unknown descendants.
    pub fn adopt_archive(
        &mut self,
        roots: &crate::manager_roots::ManagerRoots,
        game_id: &str,
        game: &Path,
        archive: &Path,
        reviewed_blake3: &str,
        approval: AdoptionApproval,
    ) -> Result<ManagedPackage> {
        self.adopt_archive_inner(
            roots,
            game_id,
            game,
            archive,
            reviewed_blake3,
            approval,
            None,
        )
    }

    /// Adopt existing content-root files with an explicit appdata base.
    #[expect(
        clippy::too_many_arguments,
        reason = "the manager roots and the appdata base are separate explicit inputs"
    )]
    pub fn adopt_archive_with_appdata(
        &mut self,
        roots: &crate::manager_roots::ManagerRoots,
        game_id: &str,
        game: &Path,
        archive: &Path,
        reviewed_blake3: &str,
        approval: AdoptionApproval,
        appdata: &Path,
    ) -> Result<ManagedPackage> {
        self.adopt_archive_inner(
            roots,
            game_id,
            game,
            archive,
            reviewed_blake3,
            approval,
            Some(appdata),
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the manager roots and the appdata base are separate explicit inputs"
    )]
    fn adopt_archive_inner(
        &mut self,
        roots: &crate::manager_roots::ManagerRoots,
        game_id: &str,
        game: &Path,
        archive: &Path,
        reviewed_blake3: &str,
        approval: AdoptionApproval,
        appdata: Option<&Path>,
    ) -> Result<ManagedPackage> {
        if approval != AdoptionApproval::Acknowledged {
            bail!("manual adoption requires explicit acknowledgement");
        }
        let _guard = lock_store(self)?;
        self.ensure_idle()?;
        self.control.checkpoint()?;
        let control = self.control.clone();
        let game = self.transaction_root(game)?;
        if self.state_root.starts_with(&game) || game.starts_with(&self.state_root) {
            bail!("manager state must be separate from the game directory");
        }
        let inspection = inspect(archive)?;
        if inspection.blake3 != reviewed_blake3 {
            bail!("archive changed since adoption preview");
        }
        let proposal = preview(
            &PlanRequest::new(roots, game_id, &game, archive)
                .with_mode(PreviewMode::Adoption)
                .with_store(Some(self))
                .with_appdata(appdata),
        )?;
        let content = match (&proposal.content_base, &proposal.content_root) {
            (Some(base), Some(root)) => Some(crate::content_root::validate(&game, base, root)?),
            _ => None,
        };
        let roots = Roots {
            game: game.clone(),
            content,
        };
        validate_plan(
            &inspection,
            &roots,
            &proposal,
            &[],
            ExistingTargets::Adopt,
            &std::collections::BTreeSet::new(),
        )?;
        let overrides = validate_ownership(self, &game, &proposal, None)?;
        if !overrides.is_empty() {
            return Err(coded(
                crate::error::ErrorCode::Conflict,
                "adopted files are owned by another managed package; uninstall that package first",
            ));
        }
        let conflicts = self.conflicting_packages(&game, None, &inspection.blake3)?;
        if !conflicts.is_empty() {
            bail!("adoption conflicts with installed {}", conflicts.join(", "));
        }
        let staging = Builder::new()
            .prefix("adopt-")
            .tempdir_in(&self.state_root)?;
        control.checkpoint()?;
        let files =
            super::staging::stage_plan(archive, &inspection, &proposal, staging.path(), &control)?;
        control.checkpoint()?;
        super::content::validate_staged_content(&proposal, staging.path())?;
        if inspect(archive)?.blake3 != reviewed_blake3 {
            bail!("archive changed during adoption verification");
        }
        for file in &files {
            control.checkpoint()?;
            let target = roots.target(file.root, &file.destination)?;
            let metadata = fs::symlink_metadata(&target)?;
            if !metadata.is_file()
                || metadata.file_type().is_symlink()
                || metadata.len() != file.bytes
                || digest_file(&target, &control)? != file.blake3
            {
                bail!(
                    "manual file does not match selected archive: {}",
                    target.display()
                );
            }
        }
        control.checkpoint()?;
        self.keep_archive(archive, reviewed_blake3, None, Some(game_id))?;
        let id = staging
            .path()
            .file_name()
            .context("missing adoption id")?
            .to_string_lossy()
            .to_string();
        self.commit_install(
            &id,
            super::commit::InstallJournal::Unjournaled,
            &game,
            reviewed_blake3,
            &files,
            &[],
            &[],
            roots.content.as_deref(),
            None,
            None,
            None,
            None,
        )?;
        self.installed(&game)?
            .into_iter()
            .find(|package| package.id == id)
            .context("adopted package missing after commit")
    }
}
