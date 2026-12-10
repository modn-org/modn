//! Plan values shared by the resolvers, previews and callers.
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::PathBuf;

/// Proposed metadata-only file operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PlannedFile {
    /// Entry path inside the archive.
    pub source: String,
    /// Game-relative destination path.
    pub destination: String,
    /// Declared uncompressed size.
    pub bytes: u64,
    /// Recognized mod layout category.
    pub kind: String,
    /// Exclusive, newly created subdirectory owned as a unit, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owned_directory: Option<String>,
    /// Installation root that contains the destination: `game` or `content`.
    pub root: String,
}

/// Blocker that prevents a proposed installation.
#[expect(missing_docs, reason = "Field and variant names state their meaning")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PlanIssue {
    /// Stable machine-readable issue code.
    pub code: String,
    pub message: String,
    /// Exact game-relative tool executable path that explicit approval can clear, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executable: Option<String>,
}

/// Whether a proposal may be submitted for approved installation.
#[expect(missing_docs, reason = "Field and variant names state their meaning")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum PlanStatus {
    /// No blockers; still requires explicit approval.
    Reviewable,
    Blocked,
}

impl fmt::Display for PlanStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Reviewable => "reviewable",
            Self::Blocked => "blocked",
        })
    }
}

/// Read-only installation proposal; not write authorization.
#[expect(missing_docs, reason = "Field and variant names state their meaning")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct InstallPlan {
    pub archive_blake3: String,
    pub game_installation: PathBuf,
    pub status: PlanStatus,
    /// True: file contents have not been verified.
    pub metadata_only: bool,
    pub operations: Vec<PlannedFile>,
    pub blockers: Vec<PlanIssue>,
    /// Generated outputs intentionally omitted from installation and future ownership.
    pub skipped_generated_files: Vec<String>,
    /// Canonical appdata base, when the module declares a content root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_base: Option<PathBuf>,
    /// Validated content root, when the module declares one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_root: Option<PathBuf>,
    /// Managed destinations this plan replaces, one per shared file.
    pub overrides: Vec<crate::transactions::claim::PlanOverride>,
}
