use super::{
    source_cache_url, ArchiveCache, ArchiveDigest, CacheKey, CacheUse, GitCacheKey,
    GithubReleaseAsset, PlannedAction, SourceCandidate, SourcePolicy, SourceTransport,
};
use crate::buckets::PackageSource;
use crate::error::{code_of, coded, ErrorCode};
use crate::progress::OperationControl;
use anyhow::Result;
use std::path::PathBuf;

/// A release identity, serving source and archive digest recorded in history.
#[derive(Clone, Copy, Debug)]
#[expect(
    clippy::exhaustive_structs,
    reason = "the CLI builds this view from history fields"
)]
pub struct RecordedArchive<'a> {
    /// Game identifier.
    pub game_id: &'a str,
    /// Mod identifier.
    pub mod_id: &'a str,
    /// Recorded release version.
    pub version: &'a str,
    /// Serving source recorded when Modn installed the release.
    pub source: &'a PackageSource,
    /// BLAKE3 digest of the recorded archive.
    pub blake3: &'a str,
}

impl ArchiveCache {
    /// Return the verified cache entry for `recorded`, if one exists.
    ///
    /// This only reads the cache: it makes no network call and never writes
    /// `.digest-index.json`. A Git entry is returned only when its verified
    /// digest equals `recorded.blake3`; a manual source is searched by that
    /// digest. Other sources use the recorded source's cache key and re-verify
    /// the archive digest before a hit.
    ///
    /// # Errors
    ///
    /// Returns the error of an unreadable cache entry, an invalid archive
    /// digest or an invalid source selector.
    pub fn cached_recorded(&self, recorded: &RecordedArchive<'_>) -> Result<Option<PathBuf>> {
        match recorded.source {
            PackageSource::Git { commit, .. } => {
                let key =
                    GitCacheKey::new(recorded.game_id, recorded.mod_id, recorded.version, commit);
                Ok(self
                    .git_cached(&key)?
                    .filter(|(_, blake3)| blake3.as_str() == recorded.blake3)
                    .map(|(path, _)| path))
            }
            PackageSource::Manual { .. } => self.cached_by_pin(recorded.blake3),
            _ => {
                let digest = ArchiveDigest::new(recorded.blake3)?;
                let Some(url) = source_cache_url(recorded.source)? else {
                    return Ok(None);
                };
                let key = CacheKey::new(
                    recorded.game_id,
                    recorded.mod_id,
                    recorded.version,
                    &url,
                    digest.as_str(),
                );
                self.cached(&key)
            }
        }
    }

    /// Return the verified archive for `recorded`, refetching it when needed.
    ///
    /// A verified cache hit is returned before any transport or resolver call
    /// and writes nothing. On a miss, an `https` or `github-release` source is
    /// fetched again through the same source loop as a release. A missing Git
    /// or Nexus archive is refused with [`ErrorCode::UndoFailed`].
    ///
    /// `resolve_candidate` resolves the planned GitHub source into one fetch
    /// candidate. A returned error that is not a cancellation becomes a refused
    /// attempt, so the failure carries [`ErrorCode::DownloadFailed`] and a
    /// [`super::SourcesError`] like [`ArchiveCache::acquire_release`].
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::Cancelled`] when `control` is cancelled,
    /// [`ErrorCode::UndoFailed`] for a missing Git or Nexus archive, and
    /// [`ErrorCode::DownloadFailed`] when the refetch fails.
    pub fn acquire_recorded<F>(
        &self,
        recorded: &RecordedArchive<'_>,
        transport: &dyn SourceTransport,
        policy: SourcePolicy,
        mut resolve_candidate: F,
        control: &OperationControl,
    ) -> Result<PathBuf>
    where
        F: FnMut(&PlannedAction) -> Result<Option<SourceCandidate>>,
    {
        control.checkpoint()?;
        if let Some(path) = self.cached_recorded(recorded)? {
            return Ok(path);
        }
        match recorded.source {
            PackageSource::Git { .. } => Err(coded(
                ErrorCode::UndoFailed,
                "the recorded archive is no longer cached and this git release cannot be fetched again; reinstall it from the catalog",
            )),
            PackageSource::Nexus { .. } => Err(coded(
                ErrorCode::UndoFailed,
                "the recorded archive is no longer cached and a Nexus download needs a new nxm link; reinstall it from the catalog",
            )),
            PackageSource::Manual { .. } => Err(coded(
                ErrorCode::UndoFailed,
                "the recorded archive is no longer cached and a manual source cannot be fetched again; reinstall it from the catalog",
            )),
            PackageSource::Https { url } => {
                let digest = ArchiveDigest::new(recorded.blake3)?;
                let Some(cache_url) = source_cache_url(recorded.source)? else {
                    return Err(anyhow::anyhow!(
                        "an https source has no archive cache URL"
                    ));
                };
                let key = CacheKey::new(
                    recorded.game_id,
                    recorded.mod_id,
                    recorded.version,
                    &cache_url,
                    digest.as_str(),
                );
                let candidate = SourceCandidate::fetch(url.clone());
                self.acquire_recorded_source(recorded, &key, &candidate, transport, policy, control)
            }
            PackageSource::GithubRelease {
                repository,
                tag,
                asset,
            } => {
                let digest = ArchiveDigest::new(recorded.blake3)?;
                let selector =
                    GithubReleaseAsset::new(repository.clone(), tag.clone(), asset.clone());
                let expected = selector.download_url();
                let key = CacheKey::new(
                    recorded.game_id,
                    recorded.mod_id,
                    recorded.version,
                    &expected,
                    digest.as_str(),
                );
                let action = PlannedAction::Github {
                    selector,
                    expected: expected.clone(),
                };
                let candidate = match resolve_candidate(&action) {
                    Ok(Some(candidate)) => candidate,
                    Ok(None) => SourceCandidate::refused(
                        expected.clone(),
                        "provider metadata resolved no candidate for the recorded source",
                    ),
                    Err(error) if code_of(&error) == Some(ErrorCode::Cancelled) => {
                        return Err(error)
                    }
                    Err(error) => SourceCandidate::refused(
                        expected.clone(),
                        format!("provider metadata failed: {error:#}"),
                    ),
                };
                self.acquire_recorded_source(recorded, &key, &candidate, transport, policy, control)
            }
        }
    }

    fn acquire_recorded_source(
        &self,
        recorded: &RecordedArchive<'_>,
        key: &CacheKey<'_>,
        candidate: &SourceCandidate,
        transport: &dyn SourceTransport,
        policy: SourcePolicy,
        control: &OperationControl,
    ) -> Result<PathBuf> {
        let reference = format!(
            "{}/{} {}",
            recorded.game_id, recorded.mod_id, recorded.version
        );
        let acquired = self.acquire_from_sources(
            key,
            CacheUse::Reuse,
            std::slice::from_ref(candidate),
            transport,
            policy,
            Some(reference),
            control,
        )?;
        Ok(acquired.acquired.path)
    }
}

#[cfg(test)]
mod tests;
