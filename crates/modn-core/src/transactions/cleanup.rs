use super::install::Fault;
use super::journal::lock_store;
use super::withdrawal::{RemovalCommit, TransactionContext, WithdrawalKind};
use crate::state::Store;
use anyhow::{bail, Result};
use std::path::Path;

/// Independent authorization to remove modified files of one managed package.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CleanupApproval {
    /// Preserve all files and ownership records.
    Denied,
    /// The caller explicitly approved removal of modified owned files.
    Approved,
}

impl Store {
    /// Remove only recorded files of the selected managed package, including modifications.
    ///
    /// Refuses missing files, unsafe paths, changed exclusive-directory identities,
    /// and packages required by another package. Preserves unrecorded descendants.
    /// Backups contain current bytes; failure rolls back or retains a recovery journal.
    /// Exclusive directories remain on disk; this API never grants raw-path deletion.
    pub fn cleanup_owned(
        &mut self,
        game: &Path,
        package_id: &str,
        approval: CleanupApproval,
    ) -> Result<()> {
        self.cleanup_owned_inner(game, package_id, approval, None)
    }

    pub(super) fn cleanup_owned_inner(
        &mut self,
        game: &Path,
        package_id: &str,
        approval: CleanupApproval,
        fault: Option<Fault>,
    ) -> Result<()> {
        if approval != CleanupApproval::Approved {
            bail!("forced cleanup requires explicit approval");
        }
        let context = TransactionContext::begin(self);
        let store = &mut *context.store;
        let _guard = lock_store(store)?;
        store.ensure_idle()?;
        let mut commit = RemovalCommit::default();
        store.begin_removal(game, package_id, &mut commit)?;
        store.uninstall_kind_locked(
            game,
            package_id,
            WithdrawalKind::ForcedCleanup,
            fault,
            &mut commit,
        )
    }
}
