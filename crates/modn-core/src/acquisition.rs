//! Verified download cache for archives with `https` artifact sources.
//!
//! The layout follows Scoop's download cache: one file per archive, named
//! `<game>#<mod>#<version>#<url hash><extension>`, kept for reinstalls.
//! Unlike Scoop, Modn checks the BLAKE3 digest pinned by the package manifest
//! before a download becomes a cache entry, and again on every cache hit. A
//! cache entry is therefore always a verified artifact. Fetching is supplied
//! by the caller, so this module needs no network client.
use crate::error::{coded, ErrorCode};
use serde::Serialize;
use std::path::PathBuf;

mod cache;
mod commit;
mod digest;
mod entry_name;
pub(crate) mod git;
mod index;
mod local;
mod lookup;
mod nexus;
mod plan;
mod provider;
mod recorded;
mod release;
mod release_digest;
mod sources;
pub(crate) use commit::{CommitError, CommitSpec, Destination, DigestRule, IndexUpdate};
pub(crate) use entry_name::provider_archive_prefix;
#[cfg(test)]
pub(crate) use git::tree::ForcedUnconfirmed;
pub use git::{GitAcquired, GitCacheKey, GitSource};
pub(crate) use local::LocalLabel;
pub(crate) use nexus::percent_encode;
pub use nexus::{
    NexusApiKey, NexusDownloadGrant, NexusDownloadUrl, NexusFile, NexusFileMetadata, NexusFileRef,
    NexusGameDomain, NexusRequest, UncatalogedNexus,
};
pub use plan::{plan_sources, source_cache_url, PlannedAction, PlannedSource};
pub use provider::GithubReleaseAsset;
pub use recorded::RecordedArchive;
pub use release::{PeerFetch, ReleaseAcquired, ReleaseResolver};
pub use release_digest::{ArchiveDigest, ReleaseDigest};
pub use sources::{
    FetchError, SourceAttempt, SourceBody, SourceCandidate, SourceFailure, SourcePolicy,
    SourceTarget, SourceTransport, SourcesAcquired, SourcesError, CONNECT_TIMEOUT,
    READ_INACTIVITY_TIMEOUT, RETRIES_PER_SOURCE,
};

/// Largest archive Modn downloads; a longer response is refused.
pub const MAX_DOWNLOAD_BYTES: u64 = 4 << 30;

pub(crate) fn cancelled() -> anyhow::Error {
    coded(
        ErrorCode::Cancelled,
        "operation cancelled before the commit point",
    )
}

/// One release's archive, as the package manifest pins it.
#[expect(missing_docs, reason = "Field and variant names state their meaning")]
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct CacheKey<'a> {
    pub game_id: &'a str,
    /// Package identifier within its bucket and game.
    pub mod_id: &'a str,
    pub version: &'a str,
    /// `https` artifact source.
    pub url: &'a str,
    blake3: ArchiveDigest,
}

impl<'a> CacheKey<'a> {
    /// Name one verified archive cache entry.
    ///
    /// # Panics
    ///
    /// Panics when `blake3` is not exactly 64 lowercase hexadecimal
    /// characters. Every caller holds a validated pin or a computed digest.
    #[must_use]
    pub fn new(
        game_id: &'a str,
        mod_id: &'a str,
        version: &'a str,
        url: &'a str,
        blake3: &str,
    ) -> Self {
        let blake3 =
            ArchiveDigest::new(blake3).expect("cache key requires a BLAKE3 archive digest");
        Self {
            game_id,
            mod_id,
            version,
            url,
            blake3,
        }
    }

    /// The archive digest this entry must match.
    #[must_use]
    pub fn blake3(&self) -> &str {
        self.blake3.as_str()
    }

    pub(crate) fn digest(&self) -> &ArchiveDigest {
        &self.blake3
    }
}

#[expect(missing_docs, reason = "The name states the item's meaning")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CacheUse {
    /// Use a verified entry; download only when none exists.
    Reuse,
    /// Download again and replace any entry, as Scoop's `--no-cache` does.
    Refresh,
}

#[expect(missing_docs, reason = "Field and variant names state their meaning")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Origin {
    Cache,
    Download,
}

/// A verified archive in the cache.
#[expect(missing_docs, reason = "Field and variant names state their meaning")]
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Acquired {
    pub path: PathBuf,
    pub origin: Origin,
}

/// One file in the cache, as `modn cache show` lists it.
#[expect(missing_docs, reason = "Field and variant names state their meaning")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct CacheEntry {
    pub game_id: String,
    pub mod_id: String,
    pub version: String,
    pub bytes: u64,
    pub path: PathBuf,
    /// True for a `git-<commit>-<sha256>.zip` name from an earlier build.
    ///
    /// Retired entries are listed and removed, but never used for an install.
    pub retired: bool,
    /// True for the copy of an archive that the user installed from a file.
    ///
    /// Modn may not be able to download such an archive again.
    pub local: bool,
}

#[expect(missing_docs, reason = "The name states the item's meaning")]
#[derive(Debug, Clone)]
pub struct ArchiveCache {
    root: PathBuf,
}

#[cfg(test)]
mod tests;
