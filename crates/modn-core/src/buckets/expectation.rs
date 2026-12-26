//! What a catalog sync expects of a revision before it trusts it.
//!
//! A known bucket expects the signer fingerprint that `main` lists. A
//! catalog that the user follows by signer key expects that exact key and,
//! when the hosts came from the key's signed record, the catalog digest that
//! the record names. Both checks run before signature verification and
//! before any registration, snapshot, cache or retired-key file is written.

use super::signature::{CatalogKeyId, CatalogPublicKey};
use crate::bucket_digest::catalog_digest;
use crate::error::{coded, ErrorCode};
use anyhow::Result;
use std::path::Path;

/// The signer and content that a sync requires.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum CatalogExpectation {
    /// The signer fingerprint that the official `main` bucket lists for a
    /// known bucket.
    KnownFingerprint(CatalogKeyId),
    /// The signer key that the user follows.
    FollowedKey {
        /// The followed minisign key.
        key: CatalogPublicKey,
        /// The `blake3:<hex>` catalog digest from the key's signed record,
        /// when the sync hosts came from that record.
        digest: Option<String>,
    },
}

impl CatalogExpectation {
    /// Whether this is the fingerprint of a known bucket.
    pub(in crate::buckets) fn is_known_bucket(&self) -> bool {
        matches!(self, Self::KnownFingerprint(_))
    }

    /// Refuse a revision whose `catalog.pub` is not the expected signer, or
    /// whose catalog digest differs from the expected digest.
    pub(in crate::buckets) fn check(
        &self,
        name: &str,
        root: &Path,
        revision_key: Option<&CatalogPublicKey>,
    ) -> Result<()> {
        match self {
            Self::KnownFingerprint(expected) => {
                let Some(actual) = revision_key.map(CatalogPublicKey::key_id) else {
                    return Ok(());
                };
                if actual != *expected {
                    return Err(coded(
                        ErrorCode::BucketFingerprintMismatch,
                        format!(
                            "Catalog for known bucket {name} publishes signer key {actual}, but the official main bucket lists {expected}; the fingerprint mismatch refused the sync and nothing was written."
                        ),
                    ));
                }
            }
            Self::FollowedKey { key, digest } => {
                if let Some(actual) = revision_key.filter(|actual| *actual != key) {
                    return Err(coded(
                        ErrorCode::BucketFingerprintMismatch,
                        format!(
                            "Catalog {name} publishes signer key {}, but you follow key {}; the sync was refused and nothing was written.",
                            actual.key_id(),
                            key.key_id()
                        ),
                    ));
                }
                if let Some(expected) = digest {
                    let actual = catalog_digest(root)?;
                    if actual.as_str() != expected {
                        return Err(coded(
                            ErrorCode::DigestMismatch,
                            format!(
                                "Catalog {name} has digest {actual}, but the signed record of key {} names {expected}; the host or the record is stale, and nothing was written.",
                                key.key_id()
                            ),
                        ));
                    }
                }
            }
        }
        Ok(())
    }
}
