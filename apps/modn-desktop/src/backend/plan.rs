//! The desktop's typed view of the CLI's read-only installation plan document.
//!
//! The desktop links no `modn-core`, so it decodes its own mirror of the
//! fields it reads. It compares plans only by their review identity.

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Whether the CLI may install the plan after approval.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum PlanStatus {
    Reviewable,
    Blocked,
}

/// One file the plan proposes.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct PlannedFile {
    pub source: String,
    pub destination: String,
}

/// One reason the plan cannot install.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct PlanIssue {
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub executable: Option<String>,
}

/// A read-only installation plan document from `modn install --dry-run --json`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct PlanDocument {
    pub archive_blake3: String,
    pub status: PlanStatus,
    pub metadata_only: bool,
    pub operations: Vec<PlannedFile>,
    pub blockers: Vec<PlanIssue>,
    pub review_identity: String,
}

impl PlanDocument {
    /// Decode a CLI answer. A malformed answer is an error.
    pub(crate) fn decode(value: Value) -> anyhow::Result<Self> {
        let document: Self = serde_json::from_value(value)
            .context("Backend returned a malformed installation plan")?;
        let identity = &document.review_identity;
        if identity.len() != 64
            || !identity
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            bail!("Backend returned an installation plan without a valid review identity");
        }
        Ok(document)
    }

    /// Whether the desktop may offer the plan for approval.
    pub(crate) fn reviewable(&self) -> bool {
        self.status == PlanStatus::Reviewable
            && self.metadata_only
            && self.blockers.is_empty()
            && !self.operations.is_empty()
            && self.operations.iter().all(|operation| {
                !operation.source.trim().is_empty() && !operation.destination.trim().is_empty()
            })
    }

    /// Whether `fresh` is the same plan, by review identity.
    pub(crate) fn same_review(&self, fresh: &Self) -> bool {
        self.review_identity == fresh.review_identity
    }
}
