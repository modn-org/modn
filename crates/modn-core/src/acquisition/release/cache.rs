use super::ReleaseAcquired;
use crate::acquisition::{
    source_cache_url, ArchiveCache, ArchiveDigest, CacheKey, GitCacheKey, ReleaseDigest,
};
use crate::buckets::{BucketPackage, PackageSource};
use anyhow::{Context, Result};

impl ArchiveCache {
    /// Return the verified cache entry that serves `release`, if one exists.
    ///
    /// The lookup reads the cache only. It calls no resolver or transport. With
    /// several verified entries, the source that owns the first entry in
    /// manifest order is named. A Git entry reports its computed digest; an
    /// archive entry reports the catalog pin.
    ///
    /// # Errors
    ///
    /// Returns the error of an unreadable cache entry or an invalid source.
    pub fn cached_release(&self, release: &BucketPackage) -> Result<Option<ReleaseAcquired>> {
        for source in &release.package.sources {
            match source {
                PackageSource::Git { commit, .. } => {
                    let key = git_key(release, commit);
                    if let Some((path, blake3)) = self.git_cached(&key)? {
                        return Ok(Some(ReleaseAcquired {
                            path,
                            digest: ReleaseDigest::computed(&blake3)?,
                            source: source.clone(),
                            attempts: Vec::new(),
                        }));
                    }
                }
                _ => {
                    let Some(url) = source_cache_url(source)? else {
                        continue;
                    };
                    let key = release_key(release, &url)?;
                    let expected = self.path(&key);
                    if !expected.is_file() {
                        continue;
                    }
                    if self.cached(&key)? == Some(expected.clone()) {
                        return Ok(Some(ReleaseAcquired {
                            path: expected,
                            digest: ReleaseDigest::from_pin(release.package.pin())?,
                            source: source.clone(),
                            attempts: Vec::new(),
                        }));
                    }
                }
            }
        }
        for source in &release.package.sources {
            let Some(url) = source_cache_url(source)? else {
                continue;
            };
            let probe = release_key(release, &url)?;
            let Some(path) = self.cached(&probe)? else {
                continue;
            };
            let owner = release
                .package
                .sources
                .iter()
                .find(|candidate| {
                    source_cache_url(candidate)
                        .ok()
                        .flatten()
                        .is_some_and(|url| {
                            release_key(release, &url).is_ok_and(|key| self.path(&key) == path)
                        })
                })
                .cloned()
                .unwrap_or_else(|| source.clone());
            return Ok(Some(ReleaseAcquired {
                path,
                digest: ReleaseDigest::from_pin(release.package.pin())?,
                source: owner,
                attempts: Vec::new(),
            }));
        }
        Ok(None)
    }
}

pub(super) fn release_key<'a>(release: &'a BucketPackage, url: &'a str) -> Result<CacheKey<'a>> {
    let pin = release
        .package
        .pin()
        .context("an archive source needs a package BLAKE3 pin")?;
    let digest = ArchiveDigest::new(pin)?;
    Ok(CacheKey::new(
        &release.package.game,
        &release.package.id,
        &release.package.version,
        url,
        digest.as_str(),
    ))
}

pub(super) fn git_key<'a>(release: &'a BucketPackage, commit: &'a str) -> GitCacheKey<'a> {
    GitCacheKey::new(
        &release.package.game,
        &release.package.id,
        &release.package.version,
        commit,
    )
}
