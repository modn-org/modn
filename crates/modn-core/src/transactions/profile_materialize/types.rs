use super::super::journal::{JournalAction, JournalFile, Roots};
use super::super::restore::RestoreCandidate;
use crate::state::profiles::append_package;
use anyhow::{bail, Result};
use rusqlite::{params, Transaction};
use std::path::{Path, PathBuf};

/// What a profile toggle does to one game file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ToggleAction {
    /// Remove the file because no enabled package claims the path.
    Remove,
    /// Restore the next enabled claimant's verified bytes.
    Restore,
    /// Replace the current winner's file with the toggled package's bytes.
    Replace,
    /// Create the toggled package's file where no managed winner exists.
    Create,
}

impl ToggleAction {
    /// The lowercase name used by `--json`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Remove => "remove",
            Self::Restore => "restore",
            Self::Replace => "replace",
            Self::Create => "create",
        }
    }
}

/// One game file a profile toggle changes.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ToggleChange {
    /// Game-relative destination path.
    pub path: String,
    /// What happens to the file.
    pub action: ToggleAction,
    /// Package that supplied the bytes before the toggle.
    pub from: Option<String>,
    /// Package that supplies the bytes after the toggle.
    pub to: Option<String>,
}

/// The stored state and file changes of one profile enable or disable.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ProfileToggle {
    /// User-facing profile name.
    pub profile: String,
    /// Managed package whose membership changes.
    pub package: String,
    /// Enabled flag after a successful toggle.
    pub enabled: bool,
    /// Whether this profile decides the files on disk.
    pub active: bool,
    /// File changes in execution order.
    pub changes: Vec<ToggleChange>,
    /// Packages whose files this change removes or replaces, and whose archive
    /// is not in the cache. The opposite change cannot write these files.
    pub unrestorable: Vec<String>,
}

/// The stored state and file changes of one profile apply.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ProfileApply {
    /// User-facing profile name.
    pub profile: String,
    /// Whether this profile decides the files on disk.
    pub active: bool,
    /// File changes in execution order.
    pub changes: Vec<ToggleChange>,
}

/// The file changes of one package repair.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PackageRepair {
    /// Managed package whose files the repair writes.
    pub package: String,
    /// File changes in execution order: `Create` for a missing file and
    /// `Replace` for a changed one.
    pub changes: Vec<ToggleChange>,
}

/// The result of one `profile priority` run.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PriorityReport {
    /// User-facing profile name.
    pub profile: String,
    /// Managed package that moved.
    pub package: String,
    /// One-based rank after the run.
    pub rank: usize,
    /// Whether the run also applied the new order to the game files.
    pub applied: bool,
    /// File changes in execution order.
    pub changes: Vec<ToggleChange>,
    /// Whether the run was a dry run.
    pub dry_run: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::transactions) enum WriteBack {
    Toggle {
        profile_id: String,
        package: String,
        enabled: bool,
        joins: bool,
    },
    Apply {
        profile_id: String,
        ranks: Option<Vec<String>>,
    },
    Ranks {
        profile_id: String,
        order: Vec<String>,
    },
    Repair,
}

impl WriteBack {
    pub(in crate::transactions) fn journal(&self) -> Option<(JournalAction, &str)> {
        match self {
            Self::Toggle { package, .. } => Some((JournalAction::ProfileToggle, package)),
            Self::Apply { .. } | Self::Repair => Some((JournalAction::ProfileApply, "")),
            Self::Ranks { .. } => None,
        }
    }

    pub(in crate::transactions) fn journal_label(&self) -> Option<&'static str> {
        match self {
            Self::Toggle { .. } => Some("profile toggle"),
            Self::Apply { .. } => Some("profile apply"),
            Self::Repair => Some("package repair"),
            Self::Ranks { .. } => None,
        }
    }

    pub(in crate::transactions) fn removing_package(&self) -> Option<&str> {
        match self {
            Self::Toggle { package, .. } => Some(package),
            Self::Apply { .. } | Self::Ranks { .. } | Self::Repair => None,
        }
    }

    pub(in crate::transactions) fn apply_state(&self, tx: &Transaction<'_>) -> Result<()> {
        match self {
            Self::Toggle {
                profile_id,
                package,
                joins: true,
                ..
            } => {
                append_package(tx, profile_id, package)?;
            }
            Self::Toggle {
                profile_id,
                package,
                enabled,
                joins: false,
            } => {
                let updated = tx.execute(
                    "UPDATE profile_packages SET enabled=?1 WHERE profile_id=?2 AND package_id=?3",
                    params![enabled, profile_id, package],
                )?;
                if updated != 1 {
                    bail!(
                        "profile membership changed while the toggle committed; run 'modn doctor'"
                    );
                }
            }
            Self::Apply { profile_id, ranks } => {
                if let Some(ranks) = ranks {
                    super::commit::write_applied_ranks(tx, profile_id, ranks)?;
                }
            }
            Self::Ranks { profile_id, order } => {
                super::commit::write_applied_ranks(tx, profile_id, order)?;
            }
            Self::Repair => {}
        }
        Ok(())
    }
}

pub(in crate::transactions) enum EntryEffect {
    Create {
        new_bytes: RestoreCandidate,
        archive: PathBuf,
    },
    Replace {
        new_bytes: RestoreCandidate,
        archive: PathBuf,
    },
    Restore {
        new_bytes: RestoreCandidate,
        archive: PathBuf,
    },
    Remove,
}

impl EntryEffect {
    pub(in crate::transactions) fn new_bytes(&self) -> Option<(&RestoreCandidate, &Path)> {
        match self {
            Self::Create { new_bytes, archive }
            | Self::Replace { new_bytes, archive }
            | Self::Restore { new_bytes, archive } => Some((new_bytes, archive.as_path())),
            Self::Remove => None,
        }
    }
}

pub(in crate::transactions) struct MaterializeEntry {
    pub(in crate::transactions) change: ToggleChange,
    pub(in crate::transactions) file: JournalFile,
    pub(in crate::transactions) effect: EntryEffect,
}

pub(in crate::transactions) struct PreparedMaterialize {
    pub(in crate::transactions) roots: Roots,
    pub(in crate::transactions) entries: Vec<MaterializeEntry>,
    pub(in crate::transactions) write_back: WriteBack,
}
