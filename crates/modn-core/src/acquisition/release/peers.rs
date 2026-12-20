//! Peers as the last artifact source of a redistributable release.
//!
//! Core asks the resolver for a peer copy only after every manifest source
//! failed. The resolver verifies each chunk against the BLAKE3 pin while it
//! downloads; core then moves the file into the cache through the same digest
//! check as any other source, so a peer can never supply other bytes.

use super::cache::release_key;
use super::{classify, ends_acquisition, observed, ReleaseAcquired, ReleaseResolver};
use crate::acquisition::{
    source_cache_url, ArchiveCache, CacheUse, ReleaseDigest, SourceAttempt, SourceFailure,
};
use crate::buckets::BucketPackage;
use crate::error::{code_of, ErrorCode};
use crate::progress::OperationControl;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

/// What a peer lookup returned.
#[derive(Debug, Default)]
#[non_exhaustive]
pub struct PeerFetch {
    /// One attempt per peer that Modn tried, in order.
    pub attempts: Vec<SourceAttempt>,
    /// The verified archive that a peer served, inside the staging folder.
    pub archive: Option<PathBuf>,
}

impl PeerFetch {
    /// A lookup that tried `attempts` and kept the archive at `archive`.
    #[must_use]
    pub fn new(attempts: Vec<SourceAttempt>, archive: Option<PathBuf>) -> Self {
        Self { attempts, archive }
    }
}

/// The cache URL under which a peer copy is stored: the first manifest
/// source with a cache identity, so a later install finds it, or the pin.
fn peer_cache_url(release: &BucketPackage, pin: &str) -> String {
    release
        .package
        .sources
        .iter()
        .find_map(|source| source_cache_url(source).ok().flatten())
        .unwrap_or_else(|| format!("peer:blake3:{pin}"))
}

/// Try the peers that hold the archive of a redistributable `release`.
pub(super) fn acquire_from_peers(
    cache: &ArchiveCache,
    release: &BucketPackage,
    cache_use: CacheUse,
    resolver: &dyn ReleaseResolver,
    control: &OperationControl,
    attempts: &mut Vec<SourceAttempt>,
) -> Result<Option<ReleaseAcquired>> {
    if !release.package.redistributable {
        return Ok(None);
    }
    let Some(pin) = release.package.pin() else {
        return Ok(None);
    };
    let staging = tempfile::tempdir().context("create a folder for the peer download")?;
    let fetched = resolver.peers(release, pin, staging.path(), control)?;
    let Some(archive) = fetched.archive else {
        for attempt in fetched.attempts {
            observed(resolver, release, attempts, attempt);
        }
        return Ok(None);
    };
    let url = peer_cache_url(release, pin);
    let key = release_key(release, &url)?;
    let outcome = cache.acquire_with_control(
        &key,
        cache_use,
        Some(release.reference().to_string()),
        control,
        |_| open(&archive),
    );
    for attempt in fetched.attempts {
        observed(resolver, release, attempts, attempt);
    }
    let acquired = match outcome {
        Ok(acquired) => acquired,
        Err(error) if ends_acquisition(&error) => return Err(error),
        Err(error) => {
            let failure = match code_of(&error) {
                Some(ErrorCode::DigestMismatch) => SourceFailure::DigestMismatch {
                    expected: pin.to_owned(),
                    actual: file_digest(&archive)?,
                },
                _ => classify(&error),
            };
            let failure = SourceAttempt::failed("peer copy", 1, failure);
            observed(resolver, release, attempts, failure);
            return Ok(None);
        }
    };
    Ok(Some(ReleaseAcquired {
        path: acquired.path,
        digest: ReleaseDigest::from_pin(Some(pin))?,
        source: release
            .package
            .sources
            .first()
            .cloned()
            .context("a release has at least one source")?,
        attempts: std::mem::take(attempts),
    }))
}

fn open(path: &Path) -> Result<(std::fs::File, Option<u64>)> {
    let file = std::fs::File::open(path)
        .with_context(|| format!("open the peer copy {}", path.display()))?;
    let size = file.metadata()?.len();
    Ok((file, Some(size)))
}

fn file_digest(path: &Path) -> Result<String> {
    let mut hasher = blake3::Hasher::new();
    hasher
        .update_reader(std::fs::File::open(path)?)
        .with_context(|| format!("read the peer copy {}", path.display()))?;
    Ok(hasher.finalize().to_hex().to_string())
}
