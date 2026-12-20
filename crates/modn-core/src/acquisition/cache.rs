use super::commit::{CommitError, CommitSpec, Destination, DigestRule, IndexUpdate};
use super::entry_name::{component, extension, parse_entry_name, parse_retired_entry_name};
use super::{Acquired, ArchiveCache, CacheEntry, CacheKey, CacheUse, Origin, MAX_DOWNLOAD_BYTES};
use crate::error::{coded, with_code, ErrorCode, ResultExt};
use crate::progress::{DownloadReader, OperationControl};
use anyhow::{Context, Result};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

#[expect(missing_docs, reason = "Method names state their behavior")]
impl ArchiveCache {
    /// Use `root` as the cache directory; it is created on first download.
    #[must_use]
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Entry path for `key`: `<game>#<mod>#<version>#<url hash><extension>`.
    #[must_use]
    pub fn path(&self, key: &CacheKey<'_>) -> PathBuf {
        self.entry_path(key.game_id, key.mod_id, key.version, key.url)
    }

    fn entry_path(&self, game_id: &str, mod_id: &str, version: &str, url: &str) -> PathBuf {
        let url_hash = &blake3::hash(url.as_bytes()).to_hex()[..7];
        self.root.join(format!(
            "{}#{}#{}#{url_hash}{}",
            component(game_id),
            component(mod_id),
            component(version),
            extension(url)
        ))
    }

    /// List cache entries, optionally only those of one mod, sorted by name.
    ///
    /// Entries named by an earlier build as `git-<commit>-<sha256>.zip` are
    /// listed with `retired` set so `modn cache rm` can reclaim their space.
    pub fn entries(&self, mod_id: Option<&str>) -> Result<Vec<CacheEntry>> {
        let reader = match fs::read_dir(&self.root) {
            Ok(reader) => reader,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(err) => return Err(err.into()),
        };
        let mut entries = Vec::new();
        for item in reader {
            let item = item?;
            let metadata = item.metadata()?;
            let name = item.file_name().to_string_lossy().into_owned();
            let (game_id, entry_mod, version, retired) = match parse_entry_name(&name) {
                Some([game_id, entry_mod, version]) => (game_id, entry_mod, version, false),
                None => {
                    let Some([game_id, entry_mod, version]) = parse_retired_entry_name(&name)
                    else {
                        continue;
                    };
                    (game_id, entry_mod, version, true)
                }
            };
            if !metadata.is_file() {
                continue;
            }
            if mod_id.is_some_and(|wanted| component(wanted) != *entry_mod) {
                continue;
            }
            entries.push(CacheEntry {
                game_id: game_id.to_owned(),
                mod_id: entry_mod.to_owned(),
                version: version.to_owned(),
                bytes: metadata.len(),
                path: item.path(),
                retired,
            });
        }
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(entries)
    }

    /// Return a verified archive for `key`, downloading it when needed.
    ///
    /// `fetch` opens the response body for the URL. The body is written to
    /// `<entry>.download`, checked against the pinned digest and the size
    /// limit, then renamed into place. A failed check removes the partial file.
    pub fn acquire<R: Read>(
        &self,
        key: &CacheKey<'_>,
        cache_use: CacheUse,
        fetch: impl FnOnce(&str) -> Result<R>,
    ) -> Result<Acquired> {
        self.acquire_limited(key, cache_use, MAX_DOWNLOAD_BYTES, fetch)
    }

    /// Return a verified archive for `key`, reporting progress and honouring
    /// cancellation through `control`.
    ///
    /// `fetch` returns the response body and its expected length, when the
    /// source states one. Every [`crate::progress::ProgressEvent::Download`]
    /// event names `package`. A cancellation before the commit point stops
    /// the read, and the cache keeps no partial entry.
    ///
    /// # Errors
    ///
    /// Returns the error of `fetch`, a [`crate::progress::Cancelled`] wrapped
    /// in an I/O error, or [`ErrorCode::DigestMismatch`].
    pub fn acquire_with_control<R: Read>(
        &self,
        key: &CacheKey<'_>,
        cache_use: CacheUse,
        package: Option<String>,
        control: &OperationControl,
        fetch: impl FnOnce(&str) -> Result<(R, Option<u64>)>,
    ) -> Result<Acquired> {
        self.acquire(key, cache_use, |url| {
            let (body, total) = fetch(url)?;
            Ok(DownloadReader::new(
                body,
                total,
                package.clone(),
                control.clone(),
            )?)
        })
    }

    pub(super) fn acquire_limited<R: Read>(
        &self,
        key: &CacheKey<'_>,
        cache_use: CacheUse,
        limit: u64,
        fetch: impl FnOnce(&str) -> Result<R>,
    ) -> Result<Acquired> {
        if cache_use == CacheUse::Reuse {
            if let Some(path) = self.cached(key)? {
                return Ok(Acquired {
                    path,
                    origin: Origin::Cache,
                });
            }
        }
        fs::create_dir_all(&self.root)
            .with_context(|| format!("cannot create cache directory {}", self.root.display()))?;
        let path = self.path(key);
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let body = fetch(key.url)
            .with_context(|| format!("download failed: {}", key.url))
            .code(ErrorCode::DownloadFailed)?;
        let spec = CommitSpec {
            destination: Destination::Named(name.clone()),
            limit,
            digest: DigestRule::Expected(key.digest()),
            index: IndexUpdate::RecordPin,
            temp_prefix: format!("{name}."),
        };
        let committed = self
            .commit_stream(spec, body)
            .map_err(|error| match error {
                CommitError::CreateTemp(error) | CommitError::Sync(error) => {
                    anyhow::Error::new(error)
                }
                CommitError::Copy(error) => with_code(
                    error.context(format!("download failed: {}", key.url)),
                    ErrorCode::DownloadFailed,
                ),
                CommitError::TooLarge { limit } => coded(
                    ErrorCode::DownloadFailed,
                    format!("download exceeds {limit} bytes: {}", key.url),
                ),
                CommitError::DigestMismatch { expected, actual } => coded(
                    ErrorCode::DigestMismatch,
                    format!(
                    "BLAKE3 check failed for {}/{} {}\nURL:      {}\nExpected: {}\nActual:   {}",
                    key.game_id, key.mod_id, key.version, key.url, expected, actual
                ),
                ),
                CommitError::Persist { path, source } => anyhow::Error::new(source)
                    .context(format!("cannot store cache entry {}", path.display())),
            })?;
        Ok(Acquired {
            path: committed.path,
            origin: Origin::Download,
        })
    }

    /// Remove the entries [`ArchiveCache::entries`] lists for the same filter.
    pub fn remove(&self, mod_id: Option<&str>) -> Result<Vec<CacheEntry>> {
        let entries = self.entries(mod_id)?;
        for entry in &entries {
            fs::remove_file(&entry.path)
                .with_context(|| format!("cannot remove {}", entry.path.display()))?;
        }
        Ok(entries)
    }
}
