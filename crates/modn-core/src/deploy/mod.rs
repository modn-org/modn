//! Run a module-declared deploy tool and restore the pre-run output state.
//!
//! Deploy outputs are generated files: they are reported, never claimed. A
//! snapshot of every declared output is taken before the tool runs, so a
//! failure, a cancellation, a crash or `modn undo` can restore the exact
//! pre-run bytes.

mod commit;
mod manifest;
mod paths;
mod plan;
mod recover;
mod run;
mod snapshot;
mod undo;
mod walk;

#[cfg(test)]
#[path = "snapshot_tests.rs"]
mod snapshot_tests;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod undo_tests;

pub(crate) use recover::recover_pending;
pub use manifest::{DeployChangeAction, DeployFileChange};
pub use plan::{plan_deploy, DeployOutputSummary, DeployPlan};
pub use run::{run_deploy, run_deploy_default, DeployExit, DeployResult};
pub use undo::{preview_undo_deploy, DeployUndoPlan};

/// Counts of what one deploy snapshot restore changed.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RestoreSummary {
    pub(crate) files_restored: usize,
    pub(crate) files_deleted: usize,
    pub(crate) directories_created: usize,
    pub(crate) directories_removed: usize,
}
