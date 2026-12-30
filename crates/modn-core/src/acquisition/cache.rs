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

    /// List cached archives that are retired or whose BLAKE3 digest is not in `used_digests`.
    pub fn unused_entries(
        &self,
        used_digests: &std::collections::BTreeSet<String>,
    ) -> Result<Vec<CacheEntry>> {
        let mut unused = Vec::new();
        for entry in self.entries(None)? {
            if entry.retired {
                unused.push(entry);
                continue;
            }
            let digest = blake3_hex_file(&entry.path)?;
            if !used_digests.contains(&digest) {
                unused.push(entry);
            }
        }
        Ok(unused)
    }

    /// Remove every entry reported by [`ArchiveCache::unused_entries`].
    pub fn remove_unused(
        &self,
        used_digests: &std::collections::BTreeSet<String>,
    ) -> Result<Vec<CacheEntry>> {
        let entries = self.unused_entries(used_digests)?;
        for entry in &entries {
            fs::remove_file(&entry.path)
                .with_context(|| format!("cannot remove {}", entry.path.display()))?;
        }
        Ok(entries)
    }
}

fn blake3_hex_file(path: &Path) -> Result<String> {
    let mut file =
        fs::File::open(path).with_context(|| format!("cannot read {}", path.display()))?;
    let mut hasher = blake3::Hasher::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

#[cfg(test)]
mod unused_tests {
    use super::ArchiveCache;
    use std::collections::BTreeSet;
    use std::fs;

    #[test]
    fn remove_unused_keeps_active_digests_and_removes_unreferenced_and_retired() {
        let dir = tempfile::tempdir().expect("tempdir");
        let cache = ArchiveCache::new(dir.path().to_path_buf());
        let used_bytes = b"used-archive-payload";
        let unused_bytes = b"unused-archive-payload";
        let used_path = dir.path().join("balatro#used#1.0.0#aaaaaaa.zip");
        let unused_path = dir.path().join("balatro#unused#1.0.0#bbbbbbb.zip");
        let retired_path = dir.path().join(format!(
            "balatro#old#1.0.0#git-{}-{}.zip",
            "a".repeat(40),
            "b".repeat(64)
        ));
        fs::write(&used_path, used_bytes).expect("used");
        fs::write(&unused_path, unused_bytes).expect("unused");
        fs::write(&retired_path, used_bytes).expect("retired");

        let mut active = BTreeSet::new();
        active.insert(blake3::hash(used_bytes).to_hex().to_string());

        let unused = cache.unused_entries(&active).expect("unused entries");
        assert_eq!(unused.len(), 2);
        assert!(unused.iter().any(|entry| entry.mod_id == "unused"));
        assert!(unused.iter().any(|entry| entry.retired));

        let removed = cache.remove_unused(&active).expect("remove unused");
        assert_eq!(removed.len(), 2);
        assert!(used_path.is_file(), "active archive must remain cached");
        assert!(!unused_path.exists());
        assert!(!retired_path.exists());
    }
}
