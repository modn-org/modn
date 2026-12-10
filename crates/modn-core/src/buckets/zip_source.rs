//! Signed catalog ZIP sources fetched from HTTPS or an absolute local path.
//!
//! The ZIP root holds the same files as a Git catalog. Modn inspects the
//! archive, extracts it into staging, verifies the signature and the contract
//! v2 layout, commits staged game modules, and then publishes the registration.
use super::expectation::CatalogExpectation;
use super::manifest::valid_id;
use super::mirrors::{CatalogHost, CatalogSyncTrace};
use super::rotation::CatalogKeyChange;
use super::sequence::SignedSequence;
use super::signature::CatalogKeyId;
use super::store::{bounded_json, BucketStore, Registration};
use super::sync::{sync_catalog, CatalogTransport, SyncOutcome};
use super::verify::CatalogSigner;
use crate::bucket_digest;
use crate::game_modules::CatalogModuleReport;
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

mod fetch;

use self::fetch::{download_to, extract_catalog};

/// Largest accepted catalog ZIP body.
pub const MAX_CATALOG_ZIP_BYTES: u64 = 256 * 1024 * 1024;
/// Largest accepted uncompressed size of one catalog entry.
pub const MAX_CATALOG_ENTRY_BYTES: u64 = 64 * 1024 * 1024;
/// Largest accepted total uncompressed size of a catalog ZIP.
pub const MAX_CATALOG_UNCOMPRESSED_BYTES: u64 = 1024 * 1024 * 1024;
/// Largest accepted uncompressed-to-compressed ratio of one catalog entry.
pub const MAX_CATALOG_EXPANSION_RATIO: u64 = 200;

/// An explicitly selected community catalog ZIP and its location.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct ZipCatalogSource {
    /// HTTPS URL or absolute local ZIP path. Local paths support offline fixtures.
    pub url: String,
}

impl ZipCatalogSource {
    /// Construct a source. Sync validates it before any network call.
    #[must_use]
    pub fn new(url: String) -> Self {
        Self { url }
    }

    /// True when a `--source` value selects the ZIP kind.
    #[must_use]
    pub fn selects(text: &str) -> bool {
        text.to_ascii_lowercase().ends_with(".zip")
    }

    /// Validate this source before any network call.
    pub(super) fn validate(&self) -> Result<()> {
        if self.url.starts_with("http://") {
            bail!("catalog ZIP source must use https://; plain HTTP is refused");
        }
        let local = PathBuf::from(&self.url);
        let https = self.url.strip_prefix("https://").is_some_and(|rest| {
            let host = rest.split('/').next().unwrap_or_default();
            !host.is_empty() && !host.contains(['@', '?', '#', '\\', ':'])
        });
        if (!https && !local.is_absolute())
            || self.url.chars().any(char::is_control)
            || (https && self.url.contains('\\'))
            || !Self::selects(&self.url)
        {
            bail!("catalog ZIP source must be an HTTPS URL or an absolute local ZIP file path");
        }
        Ok(())
    }

    fn label(&self) -> &str {
        &self.url
    }
}

/// Source, verified digest and signer published with one ZIP catalog.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct ZipCatalogRevision {
    /// Explicit source retained for subsequent updates.
    pub source: ZipCatalogSource,
    /// Canonical catalog digest of the published tree.
    pub digest: String,
    /// Signer key pinned at first sync.
    pub signer: CatalogSigner,
}

/// Result of one explicit ZIP catalog sync.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct ZipCatalogSync {
    /// The published source, digest and signer pin.
    #[serde(flatten)]
    pub revision: ZipCatalogRevision,
    /// True when this sync pinned the signer key.
    pub pinned: bool,
    /// Accepted rotation or revocation, when this revision carried one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_change: Option<CatalogKeyChange>,
    /// Published key statements that added no trust to this pin.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ignored_key_statements: Vec<String>,
    /// Parsed `sequence.json` from this revision, when present.
    #[serde(skip)]
    pub sequence: Option<SignedSequence>,
    /// Non-fatal warnings, such as an expired signed catalog.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<super::sequence::CatalogWarning>,
    /// Game module releases imported or ignored during this sync.
    pub modules: CatalogModuleReport,
    /// The primary, the source that served the revision and any failures.
    pub trace: CatalogSyncTrace,
}

impl From<SyncOutcome<ZipCatalogRevision>> for ZipCatalogSync {
    fn from(outcome: SyncOutcome<ZipCatalogRevision>) -> Self {
        Self {
            revision: outcome.revision,
            pinned: outcome.pinned,
            key_change: outcome.key_change,
            ignored_key_statements: outcome.ignored_key_statements,
            sequence: outcome.sequence,
            warnings: outcome.warnings,
            modules: outcome.modules,
            trace: outcome.trace,
        }
    }
}

/// Stored ZIP revision. The signer is always present for ZIP catalogs.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StoredZipCatalogRevision {
    pub(super) source: ZipCatalogSource,
    pub(super) digest: String,
    pub(super) signer: CatalogSigner,
}

impl StoredZipCatalogRevision {
    pub(super) fn revision(self) -> ZipCatalogRevision {
        ZipCatalogRevision {
            source: self.source,
            digest: self.digest,
            signer: self.signer,
        }
    }
}

impl From<ZipCatalogRevision> for StoredZipCatalogRevision {
    fn from(revision: ZipCatalogRevision) -> Self {
        Self {
            source: revision.source,
            digest: revision.digest,
            signer: revision.signer,
        }
    }
}

struct ZipTransport<F> {
    open: F,
}

impl<F> CatalogTransport for ZipTransport<F>
where
    F: FnMut(&ZipCatalogSource) -> Result<Box<dyn Read>>,
{
    type Source = ZipCatalogSource;
    type Revision = ZipCatalogRevision;
    type Fetched = PathBuf;

    const KIND_NAME: &'static str = "ZIP";
    const STAGE_PREFIX: &'static str = "zip-catalog-";
    const LOCK_BUSY: &'static str = "catalog sync already running";

    fn previous(&self, store: &BucketStore, name: &str) -> Result<Option<Self::Revision>> {
        let previous = store.zip_revision(name)?;
        if previous.is_none() && store.registrations()?.contains_key(name) {
            bail!(
                "bucket {name} is not a ZIP catalog; remove it and sync it again to change its source kind"
            );
        }
        Ok(previous)
    }

    fn previous_source(revision: &Self::Revision) -> &Self::Source {
        &revision.source
    }

    fn previous_signer(revision: &Self::Revision) -> &CatalogSigner {
        &revision.signer
    }

    fn redirect_known(source: &Self::Source) -> Option<Self::Source> {
        super::test_hooks::known_source_redirect(&source.url).map(ZipCatalogSource::new)
    }

    fn validate_source(source: &Self::Source) -> Result<()> {
        source.validate()
    }

    fn host_of(source: &Self::Source) -> CatalogHost {
        CatalogHost::from(source)
    }

    fn source_from_host(host: &CatalogHost) -> Option<Self::Source> {
        host.zip_source()
    }

    fn fetch(&mut self, attempt: &Path, candidate: &Self::Source) -> Result<Self::Fetched> {
        let zip_path = attempt.join("catalog.zip");
        let catalog = attempt.join("catalog");
        (self.open)(candidate)
            .and_then(|reader| download_to(&zip_path, reader))
            .and_then(|()| extract_catalog(&zip_path, &catalog))?;
        fs::remove_file(&zip_path).ok();
        Ok(catalog)
    }

    fn fetched_path(fetched: &Self::Fetched) -> &Path {
        fetched.as_path()
    }

    fn verify_label(name: &str, source: &Self::Source) -> String {
        format!("ZIP catalog {name} at {}", source.label())
    }

    fn build_revision(
        &self,
        published_source: Self::Source,
        fetched: &Self::Fetched,
        signer: CatalogSigner,
    ) -> Result<Self::Revision> {
        Ok(ZipCatalogRevision {
            source: published_source,
            digest: bucket_digest::catalog_digest(fetched)?.to_string(),
            signer,
        })
    }

    fn is_unchanged(previous: &Self::Revision, current: &Self::Revision) -> bool {
        previous.digest == current.digest
    }

    fn registration_parts(
        revision: Self::Revision,
    ) -> (
        Option<super::git::StoredGitCatalogRevision>,
        Option<StoredZipCatalogRevision>,
    ) {
        (None, Some(revision.into()))
    }
}

impl BucketStore {
    /// Pinned signer of one registered catalog, whatever its source kind.
    pub fn catalog_signer(&self, name: &str) -> Result<Option<super::CatalogSigner>> {
        if !valid_id(name) || name == "main" {
            bail!("invalid or reserved bucket name");
        }
        let registration = self.registration(name)?;
        Ok(registration.catalog_signer().cloned())
    }

    /// Read the published ZIP revision without fetching.
    pub fn zip_revision(&self, name: &str) -> Result<Option<ZipCatalogRevision>> {
        if !valid_id(name) || name == "main" {
            bail!("invalid or reserved ZIP catalog name");
        }
        self.registered_zip(name)
    }

    /// Download, extract, verify and validate a community catalog ZIP before publication.
    pub fn sync_zip_with_signer(
        &self,
        name: &str,
        source: Option<ZipCatalogSource>,
        open: impl FnMut(&ZipCatalogSource) -> Result<Box<dyn Read>>,
    ) -> Result<ZipCatalogSync> {
        self.sync_zip_with_expected_fingerprint(name, source, None, open)
    }

    /// Same as [`Self::sync_zip_with_signer`], and refuses a catalog whose
    /// `catalog.pub` key ID differs from `expected_fingerprint`.
    pub fn sync_zip_with_expected_fingerprint(
        &self,
        name: &str,
        source: Option<ZipCatalogSource>,
        expected_fingerprint: Option<&CatalogKeyId>,
        open: impl FnMut(&ZipCatalogSource) -> Result<Box<dyn Read>>,
    ) -> Result<ZipCatalogSync> {
        let expected = expected_fingerprint
            .copied()
            .map(CatalogExpectation::KnownFingerprint);
        self.sync_zip_bounded(name, source, expected.as_ref(), open)
    }

    pub(in crate::buckets) fn sync_zip_bounded(
        &self,
        name: &str,
        source: Option<ZipCatalogSource>,
        expected: Option<&CatalogExpectation>,
        open: impl FnMut(&ZipCatalogSource) -> Result<Box<dyn Read>>,
    ) -> Result<ZipCatalogSync> {
        let mut transport = ZipTransport { open };
        sync_catalog(self, &mut transport, name, source, expected, None, None)
            .map(ZipCatalogSync::from)
    }

    /// Sync a registered catalog from the hosts of one signed followed-key
    /// record, without changing the registration first.
    pub fn sync_zip_from_hosts(
        &self,
        name: &str,
        hosts: &[CatalogHost],
        expected: &CatalogExpectation,
        open: impl FnMut(&ZipCatalogSource) -> Result<Box<dyn Read>>,
    ) -> Result<ZipCatalogSync> {
        let mut transport = ZipTransport { open };
        sync_catalog(
            self,
            &mut transport,
            name,
            None,
            Some(expected),
            Some(hosts),
            None,
        )
        .map(ZipCatalogSync::from)
    }

    /// Sync a ZIP catalog while persisting `followed` atomically with
    /// publication under the sync lock.
    pub fn sync_zip_following(
        &self,
        name: &str,
        source: Option<ZipCatalogSource>,
        expected: &CatalogExpectation,
        followed: &super::FollowedCatalog,
        open: impl FnMut(&ZipCatalogSource) -> Result<Box<dyn Read>>,
    ) -> Result<ZipCatalogSync> {
        let mut transport = ZipTransport { open };
        sync_catalog(
            self,
            &mut transport,
            name,
            source,
            Some(expected),
            None,
            Some(followed),
        )
        .map(ZipCatalogSync::from)
    }

    /// Sync a registered ZIP catalog from signed record hosts while persisting
    /// `followed` atomically with publication under the sync lock.
    pub fn sync_zip_from_hosts_following(
        &self,
        name: &str,
        hosts: &[CatalogHost],
        expected: &CatalogExpectation,
        followed: &super::FollowedCatalog,
        open: impl FnMut(&ZipCatalogSource) -> Result<Box<dyn Read>>,
    ) -> Result<ZipCatalogSync> {
        let mut transport = ZipTransport { open };
        sync_catalog(
            self,
            &mut transport,
            name,
            None,
            Some(expected),
            Some(hosts),
            Some(followed),
        )
        .map(ZipCatalogSync::from)
    }

    pub(super) fn registered_zip(&self, name: &str) -> Result<Option<super::ZipCatalogRevision>> {
        if !self.registrations()?.contains_key(name) {
            return Ok(None);
        }
        let registration: Registration =
            bounded_json(&self.root.join("registrations").join(format!("{name}.json")))?;
        Ok(registration.zip().cloned().map(|stored| stored.revision()))
    }
}

#[cfg(test)]
mod key_tests;
#[cfg(test)]
mod removal_tests;
#[cfg(test)]
mod snapshot_tests;
#[cfg(test)]
mod tests;
