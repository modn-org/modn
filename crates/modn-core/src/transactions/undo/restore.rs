use super::super::catalog::CatalogRelease;
use super::super::NativeInjectorPolicy;
use crate::history::HistoryFile;
use crate::planning::InstallPlan;
use std::path::PathBuf;

/// One release that an undo installs again.
#[expect(missing_docs, reason = "Field names state their meaning")]
#[derive(Debug)]
#[non_exhaustive]
pub struct UndoRestore {
    pub archive: PathBuf,
    pub plan: InstallPlan,
    /// Recorded files that the restored release must reproduce.
    pub expected: Vec<HistoryFile>,
    /// Catalog release rebuilt from the history record, when it has one.
    pub release: Option<CatalogRelease>,
    /// Nexus provenance recorded for the release, when it came from an `nxm://` link.
    pub nexus: Option<super::super::NexusProvenance>,
    /// Tool executable destinations the user approved for this restore.
    pub approved_executables: Vec<String>,
    /// Whether a recorded native injector may be restored.
    pub policy: NativeInjectorPolicy,
}

impl UndoRestore {
    /// Restore `archive` with `plan`, reproducing `expected` files.
    #[must_use]
    pub fn new(
        archive: PathBuf,
        plan: InstallPlan,
        expected: Vec<HistoryFile>,
        release: Option<CatalogRelease>,
        approved_executables: Vec<String>,
        policy: NativeInjectorPolicy,
    ) -> Self {
        Self {
            archive,
            plan,
            expected,
            release,
            nexus: None,
            approved_executables,
            policy,
        }
    }

    /// Record the Nexus provenance the restored release carried.
    #[must_use]
    pub fn with_nexus(mut self, nexus: Option<super::super::NexusProvenance>) -> Self {
        self.nexus = nexus;
        self
    }
}
