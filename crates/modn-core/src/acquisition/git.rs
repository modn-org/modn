use super::commit::{CommitError, CommitSpec, Destination, DigestRule, IndexUpdate};
use super::{ArchiveCache, ArchiveDigest, CacheUse, Origin, MAX_DOWNLOAD_BYTES};
use crate::error::{code_of, coded, ErrorCode};
use crate::progress::{CancellationToken, OperationControl};
use anyhow::{bail, Context, Result};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

mod pack;
mod run;
pub(crate) mod tree;
use pack::pack_commit;

/// A package source pinned to one full lowercase Git commit on GitHub.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct GitSource {
    /// Repository in `owner/name` form.
    pub repository: String,
    /// Full 40-character lowercase commit hash. Branches and tags are refused.
    pub commit: String,
}

/// Verified Git archive cache key. The commit names the source revision.
#[expect(missing_docs, reason = "Field and method names state their meaning")]
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct GitCacheKey<'a> {
    pub game_id: &'a str,
    pub mod_id: &'a str,
    pub version: &'a str,
    pub commit: &'a str,
}

impl<'a> GitCacheKey<'a> {
    /// Name the package release and pinned commit of one cache entry.
    #[must_use]
    pub fn new(game_id: &'a str, mod_id: &'a str, version: &'a str, commit: &'a str) -> Self {
        Self {
            game_id,
            mod_id,
            version,
            commit,
        }
    }
}

/// One fetched archive in the cache, with the digest the pipeline records.
#[expect(missing_docs, reason = "Field names state their meaning")]
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct GitAcquired {
    pub path: PathBuf,
    pub blake3: String,
    pub origin: Origin,
}

fn valid_commit(commit: &str) -> bool {
    commit.len() == 40
        && commit
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

#[cfg(any(test, feature = "test-instruction-budget"))]
fn remote_base() -> Option<String> {
    std::env::var("MODN_TEST_GIT_REMOTE_BASE")
        .ok()
        .filter(|base| !base.is_empty())
}

#[cfg(not(any(test, feature = "test-instruction-budget")))]
fn remote_base() -> Option<String> {
    None
}

fn segment(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value != "."
        && value != ".."
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
}

impl GitSource {
    /// Construct a source. Validation happens before any Git call.
    #[must_use]
    pub fn new(repository: String, commit: String) -> Self {
        Self { repository, commit }
    }

    fn repo_name(&self) -> Result<&str> {
        let parts: Vec<&str> = self.repository.split('/').collect();
        if parts.len() != 2 || !parts.iter().all(|part| segment(part)) {
            bail!("invalid Git repository; expected owner/project");
        }
        Ok(parts[1])
    }

    fn archive_wrapper(&self) -> Result<String> {
        let repo = self.repo_name()?;
        if crate::archive::validated_name(repo).is_ok() {
            return Ok(repo.to_owned());
        }
        let trimmed = repo.trim_end_matches('.');
        let safe = if trimmed.is_empty() {
            "repo".to_owned()
        } else {
            format!("repo-{trimmed}")
        };
        debug_assert!(crate::archive::validated_name(&safe).is_ok());
        Ok(safe)
    }

    /// Validate the source and return the remote URL.
    ///
    /// Test builds may map the GitHub base to a local `file` URL. Release
    /// builds never read that override and always return GitHub HTTPS.
    pub fn remote_url(&self) -> Result<String> {
        let _ = self.repo_name()?;
        if !valid_commit(&self.commit) {
            bail!("Git source commit must be exactly 40 lowercase hex characters");
        }
        let base = remote_base().unwrap_or_else(|| "https://github.com".to_owned());
        Ok(format!("{base}/{}.git", self.repository))
    }

    fn test_transport(&self, url: &str) -> bool {
        #[cfg(any(test, feature = "test-instruction-budget"))]
        {
            let _ = self;
            url.starts_with("file://")
        }
        #[cfg(not(any(test, feature = "test-instruction-budget")))]
        {
            let _ = url;
            false
        }
    }

    pub(crate) fn pack_url(
        &self,
        url: &str,
        staging: &Path,
        control: &OperationControl,
    ) -> Result<pack::PackedArchive> {
        let wrapper = self.archive_wrapper()?;
        pack_commit(
            url,
            &wrapper,
            &self.commit,
            staging,
            self.test_transport(url),
            control.token(),
        )
    }

    pub(crate) fn clone_catalog(destination: &Path, remote: &str) -> Result<()> {
        pack::clone_catalog(destination, remote, &CancellationToken::new())
    }

    /// Return a verified cached archive or fetch and pack the commit.
    pub fn acquire(
        &self,
        cache: &ArchiveCache,
        key: &GitCacheKey<'_>,
        cache_use: CacheUse,
    ) -> Result<GitAcquired> {
        self.acquire_with_control(cache, key, cache_use, &OperationControl::default())
    }

    /// Return a verified cached archive or fetch and pack the commit under
    /// `control`.
    ///
    /// A cancelled operation stops the Git child process during a fetch and
    /// keeps no cache entry. Staging is removed, and existing cache entries
    /// stay unchanged.
    ///
    /// # Errors
    ///
    /// Returns [`crate::error::ErrorCode::Cancelled`] when `control` is
    /// cancelled, and a Git source error when the fetch or pack fails.
    pub fn acquire_with_control(
        &self,
        cache: &ArchiveCache,
        key: &GitCacheKey<'_>,
        cache_use: CacheUse,
        control: &OperationControl,
    ) -> Result<GitAcquired> {
        let url = self.remote_url()?;
        self.acquire_url(&url, cache, key, cache_use, control)
    }

    fn acquire_url(
        &self,
        url: &str,
        cache: &ArchiveCache,
        key: &GitCacheKey<'_>,
        cache_use: CacheUse,
        control: &OperationControl,
    ) -> Result<GitAcquired> {
        if key.commit != self.commit {
            bail!("Git source cache key does not name the pinned commit");
        }
        control.checkpoint()?;
        if cache_use == CacheUse::Reuse {
            if let Some((path, blake3)) = cache.git_cached(key)? {
                return Ok(GitAcquired {
                    path,
                    blake3,
                    origin: Origin::Cache,
                });
            }
        }
        fs::create_dir_all(cache.root())
            .with_context(|| format!("cannot create cache directory {}", cache.root().display()))?;
        let staging = tempfile::Builder::new()
            .prefix("git-source-")
            .tempdir_in(cache.root())?;
        let packed = match self.pack_url(url, staging.path(), control) {
            Ok(packed) => packed,
            Err(error) => {
                if code_of(&error) == Some(ErrorCode::GitProcessTreeNotStopped) {
                    // A descendant may still write to staging. Leave it in
                    // place; `GIT_PROCESS_TREE_NOT_STOPPED` says why.
                    let _ = staging.keep();
                }
                return Err(error);
            }
        };
        let path = cache.git_path(key, &packed.blake3);
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let expected = ArchiveDigest::new(&packed.blake3)?;
        let staged = fs::File::open(&packed.path)
            .with_context(|| format!("cannot read staged archive {}", packed.path.display()))?;
        let spec = CommitSpec {
            destination: Destination::Named(name.clone()),
            limit: MAX_DOWNLOAD_BYTES,
            digest: DigestRule::Expected(&expected),
            index: IndexUpdate::None,
            temp_prefix: format!("{name}."),
        };
        let committed = cache.commit_stream(spec, staged).map_err(|error| match error {
            CommitError::CreateTemp(error) | CommitError::Sync(error) => {
                anyhow::Error::new(error)
                    .context(format!("cannot store cache entry {}", path.display()))
            }
            CommitError::Copy(error) => {
                error.context(format!("cannot store cache entry {}", path.display()))
            }
            CommitError::TooLarge { .. } => coded(
                ErrorCode::GitSourceUnsupportedEntry,
                "GIT_SOURCE_UNSUPPORTED_ENTRY: packed archive exceeds 4 GiB",
            ),
            CommitError::DigestMismatch { expected, actual } => coded(
                ErrorCode::DigestMismatch,
                format!(
                    "BLAKE3 check failed for staged Git archive\nExpected: {expected}\nActual:   {actual}"
                ),
            ),
            CommitError::Persist { path, source } => anyhow::Error::new(source)
                .context(format!("cannot store cache entry {}", path.display())),
        })?;
        Ok(GitAcquired {
            path: committed.path,
            blake3: committed.blake3,
            origin: Origin::Download,
        })
    }
}

impl ArchiveCache {
    fn git_name(&self, key: &GitCacheKey<'_>, blake3: &str) -> String {
        format!(
            "{}#{}#{}#git-v2-{}-blake3-{blake3}.zip",
            super::entry_name::component(key.game_id),
            super::entry_name::component(key.mod_id),
            super::entry_name::component(key.version),
            key.commit
        )
    }

    /// Cache path for one commit and archive digest.
    #[must_use]
    pub fn git_path(&self, key: &GitCacheKey<'_>, blake3: &str) -> PathBuf {
        self.root.join(self.git_name(key, blake3))
    }

    /// Return a cached Git archive whose bytes match its recorded digest.
    ///
    /// A corrupt entry is never returned; the next fetch replaces it.
    pub fn git_cached(&self, key: &GitCacheKey<'_>) -> Result<Option<(PathBuf, String)>> {
        let prefix = format!(
            "{}#{}#{}#git-v2-{}-blake3-",
            super::entry_name::component(key.game_id),
            super::entry_name::component(key.mod_id),
            super::entry_name::component(key.version),
            key.commit
        );
        self.cached_prefixed(&prefix, ".zip", Some(MAX_DOWNLOAD_BYTES))
    }
}

#[cfg(test)]
mod staging_tests;
#[cfg(test)]
mod tests;
