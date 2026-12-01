//! Crash recovery for a pending deploy or deploy undo.
//!
//! The pending journal names the snapshot that holds the pre-operation bytes.
//! Recovery restores that snapshot, so a crash leaves the game exactly at its
//! pre-operation state.

use super::snapshot;
use crate::error::{coded, ErrorCode};
use crate::state::Store;
use crate::transactions::journal::Journal;
use anyhow::Result;

/// Restore the snapshot of a pending `deploy` or `deploy_restore` journal.
///
/// The caller removes the pending rows and the snapshot directory afterwards,
/// so a second recovery finds nothing to do.
pub(crate) fn recover_pending(store: &Store, journal: &Journal) -> Result<()> {
    let pending = store.read_pending_deploy(&journal.id)?.ok_or_else(|| {
        coded(
            ErrorCode::DeployFailed,
            format!(
                "DEPLOY_FAILED: transaction {} has no pending deploy record; \
                 preserve the state and repair it manually",
                journal.id
            ),
        )
    })?;
    let snapshot_dir = store.state_root.join(&pending.snapshot);
    snapshot::restore_full(&snapshot_dir, &journal.game)?;
    Ok(())
}
