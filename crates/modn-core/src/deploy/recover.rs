use super::snapshot;
use crate::error::{coded, ErrorCode};
use crate::state::Store;
use crate::transactions::journal::Journal;
use anyhow::Result;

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
