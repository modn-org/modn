use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum PlanStatus {
    Reviewable,
    Blocked,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct PlannedFile {
    pub source: String,
    pub destination: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct PlanIssue {
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub executable: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct PlanDocument {
    pub archive_blake3: String,
    pub status: PlanStatus,
    pub metadata_only: bool,
    pub operations: Vec<PlannedFile>,
    pub blockers: Vec<PlanIssue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept_settings: Vec<String>,
    pub review_identity: String,
}

impl PlanDocument {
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

    pub(crate) fn reviewable(&self) -> bool {
        self.status == PlanStatus::Reviewable
            && self.metadata_only
            && self.blockers.is_empty()
            && !(self.operations.is_empty() && self.kept_settings.is_empty())
            && self.operations.iter().all(|operation| {
                !operation.source.trim().is_empty() && !operation.destination.trim().is_empty()
            })
    }

    pub(crate) fn same_review(&self, fresh: &Self) -> bool {
        self.review_identity == fresh.review_identity
    }
}
