//! Signed sequence plumbing shared by the catalog sync paths.

use super::super::expectation::CatalogExpectation;
use super::super::sequence::StoredSequence;
use super::verify::{verify_catalog_tree, CatalogVerification};
use super::GitCatalogRevision;
use anyhow::{anyhow, Result};
use std::path::Path;

/// Add the failing source to a staged catalog error without losing its code.
///
/// The text keeps the flattened form that users already see. A fingerprint
/// mismatch keeps [`crate::error::ErrorCode::BucketFingerprintMismatch`], and a
/// signed sequence refusal keeps its own code.
/// The error of a sync whose every host failed to fetch.
pub(crate) fn unreachable_catalog(name: &str, failed_sources: &[String]) -> anyhow::Error {
    crate::error::coded(
        crate::error::ErrorCode::CatalogUnreachable,
        format!(
            "catalog {name} could not be fetched from any source:
{}",
            failed_sources.join(
                "
"
            )
        ),
    )
}

pub(crate) fn catalog_source_error(label: &str, error: anyhow::Error) -> anyhow::Error {
    let message = format!("catalog source {label} failed: {error:#}");
    match crate::error::code_of(&error) {
        Some(
            code @ (crate::error::ErrorCode::BucketFingerprintMismatch
            | crate::error::ErrorCode::CatalogRollback
            | crate::error::ErrorCode::CatalogSequenceConflict
            | crate::error::ErrorCode::DigestMismatch),
        ) => crate::error::coded(code, message),
        _ => anyhow!(message),
    }
}

pub(super) fn verify_revision(
    root: &Path,
    name: &str,
    reference: &str,
    previous: Option<&GitCatalogRevision>,
    expected: Option<&CatalogExpectation>,
    stored_sequence: Option<&StoredSequence>,
    now: u64,
) -> Result<CatalogVerification> {
    verify_catalog_tree(
        root,
        name,
        &format!("Git catalog {name} at {reference}"),
        previous.map(|revision| &revision.signer),
        expected,
        stored_sequence,
        now,
    )
}
