//! The read-only installation plan document and its review identity.
//!
//! `modn install <archive> --dry-run --json` prints one [`PlanDocument`]. It
//! holds every field of the [`InstallPlan`] and a `review_identity`. A front
//! end decodes the document, shows it, and later compares review identities
//! to learn whether the plan changed. It never compares whole plans or reads
//! the plan by string key.

use crate::error::{coded, ErrorCode};
use crate::planning::{InstallPlan, PlanStatus};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fmt;

const IDENTITY_DOMAIN: &[u8] = b"modn-install-plan-review-v1\0";

/// A deterministic identity of one installation plan.
///
/// Two plans have the same identity exactly when their canonical JSON
/// encodings are equal. The identity is a lowercase hex BLAKE3 digest.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ReviewIdentity(String);

impl ReviewIdentity {
    /// The identity of `plan`.
    ///
    /// # Errors
    ///
    /// Returns an error when the plan cannot be encoded as JSON.
    pub fn of(plan: &InstallPlan) -> Result<Self> {
        Self::of_value(IDENTITY_DOMAIN, plan)
    }

    pub(crate) fn of_value(domain: &[u8], value: &impl Serialize) -> Result<Self> {
        let canonical = serde_json::to_vec(value).context("cannot encode the installation plan")?;
        let mut hasher = blake3::Hasher::new();
        hasher.update(domain);
        hasher.update(&canonical);
        Ok(Self(hasher.finalize().to_hex().to_string()))
    }

    /// The identity as lowercase hex.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ReviewIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for ReviewIdentity {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.len() == 64
            && value
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            Ok(Self(value))
        } else {
            Err(format!("invalid review identity: {value}"))
        }
    }
}

impl std::str::FromStr for ReviewIdentity {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::try_from(value.to_owned())
    }
}

impl From<ReviewIdentity> for String {
    fn from(identity: ReviewIdentity) -> Self {
        identity.0
    }
}

/// A read-only installation plan with its review identity.
///
/// The fields are private. [`PlanDocument::new`] computes the identity, and
/// [`PlanDocument::decode`] refuses a document whose identity does not match
/// its plan. The document is not write authorization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanDocument {
    #[serde(flatten)]
    plan: InstallPlan,
    review_identity: ReviewIdentity,
}

#[derive(Deserialize)]
struct EncodedDocument {
    #[serde(flatten)]
    plan: InstallPlan,
    review_identity: ReviewIdentity,
}

impl PlanDocument {
    /// Wrap `plan` with its review identity.
    ///
    /// # Errors
    ///
    /// Returns an error when the plan cannot be encoded as JSON.
    pub fn new(plan: InstallPlan) -> Result<Self> {
        let review_identity = ReviewIdentity::of(&plan)?;
        Ok(Self {
            plan,
            review_identity,
        })
    }

    /// Decode a document and check its review identity.
    ///
    /// # Errors
    ///
    /// Returns an error for malformed JSON, and `PLAN_STALE` when the
    /// recorded identity does not match the decoded plan.
    pub fn decode(json: &str) -> Result<Self> {
        let encoded: EncodedDocument =
            serde_json::from_str(json).context("invalid installation plan document")?;
        let document = Self::new(encoded.plan)?;
        if document.review_identity != encoded.review_identity {
            return Err(coded(
                ErrorCode::PlanStale,
                "the installation plan document does not match its review identity",
            ));
        }
        Ok(document)
    }

    /// The plan.
    #[must_use]
    pub fn plan(&self) -> &InstallPlan {
        &self.plan
    }

    /// The review identity of the plan.
    #[must_use]
    pub fn review_identity(&self) -> &ReviewIdentity {
        &self.review_identity
    }

    /// The plan, consuming the document.
    #[must_use]
    pub fn into_plan(self) -> InstallPlan {
        self.plan
    }

    /// Whether a front end may offer the plan for approval.
    ///
    /// The plan must be reviewable, metadata only and free of blockers. It
    /// must propose at least one file, or keep a settings file of the player.
    /// Each proposed file needs a non-empty source and destination.
    #[must_use]
    pub fn reviewable(&self) -> bool {
        let plan = &self.plan;
        plan.status == PlanStatus::Reviewable
            && plan.metadata_only
            && plan.blockers.is_empty()
            && !(plan.operations.is_empty() && plan.kept_settings.is_empty())
            && plan.operations.iter().all(|operation| {
                !operation.source.trim().is_empty() && !operation.destination.trim().is_empty()
            })
    }
}

#[cfg(test)]
#[path = "plan_document_tests.rs"]
mod tests;
