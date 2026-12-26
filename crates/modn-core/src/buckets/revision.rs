use super::git::GitCatalogRevision;
use super::manifest::valid_id;
use super::mirrors::CatalogHost;
use super::store::BucketStore;
use super::verify::CatalogSigner;
use super::zip_source::ZipCatalogRevision;
use anyhow::{bail, Result};
use serde::Serialize;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CatalogKind {
    Git,
    Zip,
}

impl CatalogKind {
    pub(super) const fn stage_prefix(self) -> &'static str {
        match self {
            Self::Git => "git-catalog-",
            Self::Zip => "zip-catalog-",
        }
    }

    pub(super) const fn lock_busy(self) -> &'static str {
        match self {
            Self::Git => "Git catalog sync already running",
            Self::Zip => "catalog sync already running",
        }
    }
}

impl fmt::Display for CatalogKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Git => "Git",
            Self::Zip => "ZIP",
        })
    }
}

/// Source, content identity and signer of one published catalog.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
#[non_exhaustive]
pub enum CatalogRevision {
    /// A catalog published from a Git commit.
    Git(GitCatalogRevision),
    /// A catalog published from a ZIP.
    Zip(ZipCatalogRevision),
}

impl CatalogRevision {
    pub(super) fn new(host: &CatalogHost, id: String, signer: CatalogSigner) -> Self {
        match host {
            CatalogHost::Git { remote, revision } => Self::Git(GitCatalogRevision {
                source: super::GitCatalogSource::new(remote.clone(), revision.clone()),
                commit: id,
                signer,
            }),
            CatalogHost::Zip { url } => Self::Zip(ZipCatalogRevision {
                source: super::ZipCatalogSource::new(url.clone()),
                digest: id,
                signer,
            }),
        }
    }

    /// The registered primary host, retained for subsequent updates.
    #[must_use]
    pub fn host(&self) -> CatalogHost {
        match self {
            Self::Git(revision) => CatalogHost::from(&revision.source),
            Self::Zip(revision) => CatalogHost::from(&revision.source),
        }
    }

    /// The full Git commit, or the canonical digest of a ZIP catalog.
    #[must_use]
    pub fn id(&self) -> &str {
        match self {
            Self::Git(revision) => &revision.commit,
            Self::Zip(revision) => &revision.digest,
        }
    }

    /// The serialized field that holds [`Self::id`]: `commit` or `digest`.
    #[must_use]
    pub fn id_field(&self) -> &'static str {
        match self {
            Self::Git(_) => "commit",
            Self::Zip(_) => "digest",
        }
    }

    /// Where the catalog content came from, as sync messages word it.
    #[must_use]
    pub fn summary(&self) -> String {
        match self {
            Self::Git(revision) => format!("at commit {}", revision.commit),
            Self::Zip(revision) => format!("from {} at {}", revision.source.url, revision.digest),
        }
    }

    /// Signer key pinned at first sync.
    #[must_use]
    pub fn signer(&self) -> &CatalogSigner {
        match self {
            Self::Git(revision) => &revision.signer,
            Self::Zip(revision) => &revision.signer,
        }
    }
}

impl BucketStore {
    /// Read the published revision of one catalog without fetching.
    ///
    /// Returns `None` for an unregistered name and for a local folder bucket.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid name, an unreadable registration, or a
    /// catalog that was registered before catalog signing.
    pub fn catalog_revision(&self, name: &str) -> Result<Option<CatalogRevision>> {
        if !valid_id(name) || name == "main" {
            bail!("invalid or reserved catalog name");
        }
        match self.registrations()?.get(name) {
            Some(registration) => registration.revision(name),
            None => Ok(None),
        }
    }

    /// Pinned signer of one registered catalog, whatever its source kind.
    pub fn catalog_signer(&self, name: &str) -> Result<Option<CatalogSigner>> {
        if !valid_id(name) || name == "main" {
            bail!("invalid or reserved bucket name");
        }
        let registration = self.registration(name)?;
        Ok(registration.catalog_signer().cloned())
    }
}
