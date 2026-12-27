//! Signed catalog ZIP sources fetched from HTTPS or an absolute local path.
//!
//! The ZIP root holds the same files as a Git catalog. Modn inspects the
//! archive, extracts it into staging, verifies the signature and the contract
//! v2 layout, commits staged game modules, and then publishes the registration.
use super::mirrors::CatalogHost;
use super::sync::{CatalogTransport, FetchedCatalog};
use super::verify::CatalogSigner;
use anyhow::{bail, Context, Result};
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

pub(super) struct ZipTransport<F> {
    pub(super) open: F,
}

impl<F> CatalogTransport for ZipTransport<F>
where
    F: FnMut(&ZipCatalogSource) -> Result<Box<dyn Read>>,
{
    fn fetch(&mut self, attempt: &Path, host: &CatalogHost) -> Result<FetchedCatalog> {
        let source = host.zip_source().context("not a ZIP catalog host")?;
        let zip_path = attempt.join("catalog.zip");
        let tree = attempt.join("catalog");
        (self.open)(&source)
            .and_then(|reader| download_to(&zip_path, reader))
            .and_then(|()| extract_catalog(&zip_path, &tree))?;
        fs::remove_file(&zip_path).ok();
        Ok(FetchedCatalog { tree, commit: None })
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
