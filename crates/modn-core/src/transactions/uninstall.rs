use super::controlled_io::digest_file;
use super::directory::{covers, quarantine, quarantine_path};
use super::install::Fault;
use super::journal::{
    lock_store, parse_root_kind, restore_path, target_path, temp_path, JournalFile, Roots,
};
use super::withdrawal::{RemovalCommit, TransactionContext, WithdrawalKind};
use crate::error::{coded, ErrorCode};
use crate::progress::ProgressEvent;
use crate::state::{resolve_root, RootKind, Store};
use anyhow::{bail, Context, Result};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::Builder;

impl Store {
    /// Uninstall only unchanged manager-owned files, keeping reversible hard-link backups until commit.
    pub fn uninstall(&mut self, game: &Path, package_id: &str) -> Result<()> {
        let context = TransactionContext::begin(self);
        let store = &mut *context.store;
        let _guard = lock_store(store)?;
        store.ensure_idle()?;
        let mut commit = RemovalCommit::default();
        store.begin_removal(game, package_id, &mut commit)?;
        store.uninstall_locked(game, package_id, &mut commit)
    }

    pub(crate) fn removal_base(&self) -> Result<String> {
        let staging = Builder::new()
            .prefix("txn-undo-")
            .tempdir_in(&self.state_root)?;
        let base = staging
            .path()
            .file_name()
            .context("missing transaction id")?
            .to_string_lossy()
            .into_owned();
        Ok(base)
    }

    /// Arm the commit point of a removal.
    ///
    /// The next withdrawal reports the `commit` event after its preflight
    /// hashes, just before it journals and quarantines the first owned file.
    /// A cancellation during the preflight therefore stops the removal.
    pub(crate) fn begin_removal(
        &mut self,
        game: &Path,
        package_id: &str,
        commit: &mut RemovalCommit,
    ) -> Result<()> {
        let catalog = self
            .installed(game)
            .ok()
            .and_then(|packages| packages.into_iter().find(|p| p.id == package_id))
            .and_then(|package| package.catalog);
        let package = catalog.map_or_else(|| package_id.to_owned(), |c| c.to_string());
        self.control.checkpoint()?;
        commit.arm(package);
        Ok(())
    }

    pub(super) fn uninstall_locked(
        &mut self,
        game: &Path,
        package_id: &str,
        commit: &mut RemovalCommit,
    ) -> Result<()> {
        self.uninstall_kind_locked(
            game,
            package_id,
            WithdrawalKind::StandaloneUninstall,
            None,
            commit,
        )
    }

    pub(super) fn uninstall_kind_locked(
        &mut self,
        game: &Path,
        package_id: &str,
        kind: WithdrawalKind,
        fault: Option<Fault>,
        commit: &mut RemovalCommit,
    ) -> Result<()> {
        let game = self.transaction_root(game)?;
        let content = if self
            .installed(&game)?
            .iter()
            .find(|package| package.id == package_id)
            .is_some_and(|package| package.files.iter().any(|file| file.root == "content"))
        {
            Some(resolve_root(&self.connection, &game, RootKind::Content)?)
        } else {
            None
        };
        let roots = Roots { game, content };
        let id =
            self.withdraw_kind_locked(&roots, package_id, kind, fault, &BTreeSet::new(), commit)?;
        if let Err(err) = self.commit_uninstall(&id, package_id) {
            if let Err(recovery_error) = self.recover_locked() {
                bail!(
                    "{err:#}; uninstall recovery incomplete: {recovery_error:#}; run 'modn recover'"
                );
            }
            return Err(err);
        }
        self.recover_locked()
            .context("uninstall committed; cleanup incomplete, run 'modn recover'")?;
        self.prune_created(&roots)
            .context("uninstall committed; folder cleanup incomplete, run 'modn recover'")?;
        Ok(())
    }

    pub(super) fn withdraw_for_update_locked(
        &mut self,
        game: &Path,
        package_id: &str,
        commit: &mut RemovalCommit,
    ) -> Result<String> {
        let game = self.transaction_root(game)?;
        let content = if self
            .installed(&game)?
            .iter()
            .find(|package| package.id == package_id)
            .is_some_and(|package| package.files.iter().any(|file| file.root == "content"))
        {
            Some(resolve_root(&self.connection, &game, RootKind::Content)?)
        } else {
            None
        };
        let roots = Roots { game, content };
        self.withdraw_kind_locked(
            &roots,
            package_id,
            WithdrawalKind::UpdateReplacement,
            None,
            &BTreeSet::new(),
            commit,
        )
    }

    pub(crate) fn withdraw_member_locked(
        &mut self,
        game: &Path,
        package_id: &str,
        allowed: &BTreeSet<String>,
        commit: &mut RemovalCommit,
    ) -> Result<String> {
        let game = self.transaction_root(game)?;
        let content = if self
            .installed(&game)?
            .iter()
            .find(|package| package.id == package_id)
            .is_some_and(|package| package.files.iter().any(|file| file.root == "content"))
        {
            Some(resolve_root(&self.connection, &game, RootKind::Content)?)
        } else {
            None
        };
        let roots = Roots { game, content };
        self.withdraw_kind_locked(
            &roots,
            package_id,
            WithdrawalKind::StackRollback,
            None,
            allowed,
            commit,
        )
    }

    fn withdraw_kind_locked(
        &mut self,
        roots: &Roots,
        package_id: &str,
        kind: WithdrawalKind,
        fault: Option<Fault>,
        allowed: &BTreeSet<String>,
        commit: &mut RemovalCommit,
    ) -> Result<String> {
        let package_label = commit.take_package();
        if kind.requires_idle() {
            self.ensure_no_pending()?;
        }
        let package = self
            .installed(&roots.game)?
            .into_iter()
            .find(|p| p.id == package_id)
            .ok_or_else(|| {
                coded(
                    ErrorCode::PackageNotFound,
                    format!("managed package {package_id} not found for selected game"),
                )
            })?;
        if !kind.restores_shared() {
            if let Some(path) = self.shadowing_claim_path(&package.id)? {
                return Err(coded(
                    ErrorCode::Conflict,
                    format!(
                        "CONFLICT: managed package {package_id} wins a shared file; this operation cannot restore the next claimant's bytes: {path}; uninstall it with 'modn uninstall' instead"
                    ),
                ));
            }
        }
        let needed_by = super::catalog::dependents(self, &package.id)?;
        if !kind.repoints_dependents()
            && needed_by
                .iter()
                .any(|label| !allowed.contains(label.split(' ').next().unwrap_or(label)))
        {
            return Err(coded(
                ErrorCode::PackageNeeded,
                format!(
                    "managed package {package_id} is required by {}; uninstall dependents first",
                    needed_by.join(", ")
                ),
            ));
        }
        let forced = kind.forced();
        let mut files: Vec<JournalFile> = package
            .files
            .iter()
            .filter(|f| forced || !covers(&package.directories, &f.destination))
            .enumerate()
            .map(|(ordinal, f)| {
                Ok(JournalFile {
                    ordinal,
                    root: parse_root_kind(&f.root)?,
                    destination: f.destination.clone(),
                    archive_entry: String::new(),
                    blake3: f.blake3.clone(),
                    bytes: f.bytes,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let excluding = BTreeSet::from([package.id.clone()]);
        for f in &mut files {
            let target = roots.target(f.root, &f.destination)?;
            if forced {
                let metadata = fs::symlink_metadata(&target)?;
                if !metadata.is_file() || metadata.file_type().is_symlink() {
                    return Err(coded(
                        ErrorCode::Conflict,
                        format!("unsafe owned target: {}", target.display()),
                    ));
                }
                f.blake3 = digest_file(&target, &self.control)?;
                f.bytes = metadata.len();
            }
            if !target.is_file() || digest_file(&target, &self.control)? != f.blake3 {
                let claimed =
                    super::restore::next_claim(self, &roots.game, f, &excluding)?.is_some();
                return Err(if claimed {
                    coded(
                        ErrorCode::ProfileDrift,
                        format!(
                            "PROFILE_DRIFT: managed winner changed on disk; run 'modn doctor': {}",
                            target.display()
                        ),
                    )
                } else {
                    coded(
                        ErrorCode::Conflict,
                        format!(
                            "owned file missing or modified; refusing uninstall: {}",
                            target.display()
                        ),
                    )
                });
            }
        }
        for (index, root) in package.directories.iter().enumerate() {
            let path = target_path(&roots.game, root)?;
            let metadata = fs::symlink_metadata(&path)?;
            if !metadata.is_dir()
                || metadata.file_type().is_symlink()
                || fs::symlink_metadata(quarantine_path(&roots.game, root, "preflight", index)?)
                    .is_ok()
            {
                return Err(coded(
                    ErrorCode::Conflict,
                    format!("unsafe owned directory: {}", path.display()),
                ));
            }
            let identity = self.managed_directory_identity(package_id, root)?;
            super::directory::verify_directory(&path, &identity)?;
        }
        let (id, staging) = self.staging(commit.journal_id())?;
        let restores = if kind.restores_shared() {
            super::restore::stage_restores(self, &roots.game, &files, staging.path(), &excluding)?
        } else {
            std::collections::BTreeMap::new()
        };
        if let Some(package) = package_label {
            self.control.advance(ProgressEvent::Commit {
                package: Some(package),
            })?;
        }
        let _critical = crate::progress::enter_critical_section();
        self.insert_journal(
            &id,
            kind.journal_action(),
            &roots.game,
            package_id,
            None,
            &files,
            &package.directories,
        )?;
        staging.persist();
        super::restore::record_restores(self, &id, &restores)?;
        let attempt = (|| -> Result<()> {
            if !forced {
                for (index, root) in package.directories.iter().enumerate() {
                    let identity = self.managed_directory_identity(package_id, root)?;
                    quarantine(&roots.game, root, &id, index, &identity)?;
                }
            }
            for f in &files {
                if forced {
                    for root in &package.directories {
                        let identity = self.managed_directory_identity(package_id, root)?;
                        super::directory::verify_directory(
                            &target_path(&roots.game, root)?,
                            &identity,
                        )?;
                    }
                }
                let target = roots.target(f.root, &f.destination)?;
                if !target.is_file() || digest_file(&target, &self.control)? != f.blake3 {
                    return Err(coded(
                        ErrorCode::Conflict,
                        format!("owned file modified during uninstall: {}", target.display()),
                    ));
                }
                let temp = temp_path(&target, &id, f.ordinal)?;
                if !super::witness::keep(&target, &temp, &f.blake3)? {
                    return Err(coded(
                        ErrorCode::Conflict,
                        format!(
                            "owned file changed while backing it up: {}",
                            target.display()
                        ),
                    ));
                }
                fs::remove_file(&target)?;
                if let Some(restore) = restores.get(&f.ordinal) {
                    let witness = restore_path(&target, &id, f.ordinal)?;
                    super::witness::place_restore(
                        &restore.staged,
                        &witness,
                        &target,
                        restore.candidate.bytes,
                        &restore.candidate.blake3,
                    )?;
                }
                if fault.is_some_and(|fault| fault.after_files() == f.ordinal + 1) {
                    bail!("injected cleanup stop");
                }
            }
            Ok(())
        })();
        if let Err(err) = attempt {
            if matches!(fault, Some(Fault::CrashAfter(_))) {
                return Err(err);
            }
            if let Err(recovery_error) = self.recover_locked() {
                bail!(
                    "{err:#}; uninstall recovery incomplete: {recovery_error:#}; run 'modn recover'"
                );
            }
            return Err(err);
        }
        Ok(id)
    }

    fn staging(&self, explicit: Option<&str>) -> Result<(String, Staging)> {
        if let Some(id) = explicit {
            let path = self.state_root.join(id);
            fs::create_dir_all(&path)?;
            return Ok((id.to_owned(), Staging::fixed(path)));
        }
        let staging = Builder::new().prefix("txn-").tempdir_in(&self.state_root)?;
        let id = staging
            .path()
            .file_name()
            .context("missing transaction id")?
            .to_string_lossy()
            .to_string();
        let path = staging.path().to_owned();
        Ok((
            id,
            Staging {
                path,
                temporary: Some(staging),
                committed: false,
            },
        ))
    }
}

struct Staging {
    path: PathBuf,
    temporary: Option<tempfile::TempDir>,
    committed: bool,
}

impl Staging {
    fn fixed(path: PathBuf) -> Self {
        Self {
            path,
            temporary: None,
            committed: false,
        }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn persist(mut self) {
        self.committed = true;
        if let Some(directory) = self.temporary.take() {
            let _ = directory.keep();
        }
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        if self.committed || self.temporary.is_some() {
            return;
        }
        let _ = fs::remove_dir_all(&self.path);
    }
}
