use super::digest::{file_blake3, file_has_blake3};
use super::entry_name::named_digest;
use super::index::{ArchiveIndex, ArchivePin};
use super::{ArchiveCache, ArchiveDigest, CacheKey};
use anyhow::{bail, Result};
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

impl ArchiveCache {
    /// Return the verified entry for `key`, if one exists.
    ///
    /// This only reads. An entry whose digest differs from the manifest is
    /// never returned; the next download replaces it.
    pub fn cached(&self, key: &CacheKey<'_>) -> Result<Option<PathBuf>> {
        let path = self.path(key);
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            return self.cached_by_digest(key.digest());
        };
        if !metadata.is_file() {
            bail!("cache entry is not a regular file: {}", path.display());
        }
        if file_blake3(&path)? == key.blake3() {
            return Ok(Some(path));
        }
        self.cached_by_digest(key.digest())
    }

    /// Return the verified cache entry whose bytes match `digest`, if one exists.
    ///
    /// The digest index is only a hint: a listed file is re-hashed before it is
    /// returned, and a miss, stale entry, corrupt index or legacy index falls
    /// back to scanning every non-retired cache entry. This only reads; it
    /// never writes, repairs or deletes the index or a cache entry.
    pub fn cached_by_digest(&self, digest: &ArchiveDigest) -> Result<Option<PathBuf>> {
        match self.known_entry(digest)? {
            Some(path) => Ok(Some(path)),
            None => self.scan_for(digest.as_str()),
        }
    }

    pub(super) fn known_entry(&self, digest: &ArchiveDigest) -> Result<Option<PathBuf>> {
        let Some(pin) = ArchivePin::blake3(digest.as_str()) else {
            return Ok(None);
        };
        let indexed = ArchiveIndex::read(&self.root)
            .and_then(|index| index.file_name(&pin).map(|name| self.root.join(name)));
        let named = self.entries(None)?.into_iter().filter_map(|entry| {
            let name = entry.path.file_name()?.to_str()?;
            (!entry.retired && named_digest(name) == Some(digest.as_str())).then_some(entry.path)
        });
        for path in indexed.into_iter().chain(named) {
            if file_has_blake3(&path, digest.as_str())? {
                return Ok(Some(path));
            }
        }
        Ok(None)
    }

    /// Return the verified cache entry named by `pin`, if one exists.
    ///
    /// `pin` may be the raw 64-character BLAKE3 digest or carry the `blake3:`
    /// prefix stored in manifests and history. An empty or malformed pin
    /// matches no entry. This only reads.
    pub fn cached_by_pin(&self, pin: &str) -> Result<Option<PathBuf>> {
        let value = pin.strip_prefix("blake3:").unwrap_or(pin);
        let Ok(digest) = ArchiveDigest::new(value) else {
            return Ok(None);
        };
        self.cached_by_digest(&digest)
    }

    /// Return the verified cache entry for a package whose archive pin is `pin`.
    ///
    /// With `key`, the key's own entry path is checked first and other verified
    /// entries are searched by its digest. Without `key`, entries are searched
    /// by `pin` alone. This only reads.
    pub fn cached_package_pin(
        &self,
        key: Option<&CacheKey<'_>>,
        pin: &str,
    ) -> Result<Option<PathBuf>> {
        match key {
            Some(key) => self.cached(key),
            None => self.cached_by_pin(pin),
        }
    }

    pub(crate) fn listed(&self, digests: &BTreeSet<String>) -> Result<BTreeSet<String>> {
        let index = ArchiveIndex::read(&self.root).unwrap_or_default();
        let mut listed = BTreeSet::new();
        for entry in self.entries(None)?.iter().filter(|entry| !entry.retired) {
            if listed.len() == digests.len() {
                break;
            }
            let name = entry.path.file_name().unwrap_or_default().to_string_lossy();
            let digest = match named_digest(&name).or_else(|| index.digest_of(&name)) {
                Some(digest) => digest.to_owned(),
                None => match file_blake3(&entry.path) {
                    Ok(digest) => digest,
                    Err(_) => continue,
                },
            };
            if digests.contains(&digest) {
                listed.insert(digest);
            }
        }
        Ok(listed)
    }

    pub(crate) fn cached_prefixed(
        &self,
        prefix: &str,
        suffix: &str,
        max_bytes: Option<u64>,
    ) -> Result<Option<(PathBuf, String)>> {
        for entry in self.entries(None)? {
            if max_bytes.is_some_and(|max| entry.bytes > max) {
                continue;
            }
            let name = entry.path.file_name().unwrap_or_default().to_string_lossy();
            let Some(digest) = name
                .strip_prefix(prefix)
                .and_then(|rest| rest.strip_suffix(suffix))
            else {
                continue;
            };
            if digest.len() != 64
                || !digest
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            {
                continue;
            }
            let digest = digest.to_owned();
            if file_blake3(&entry.path)? == digest {
                return Ok(Some((entry.path, digest)));
            }
        }
        Ok(None)
    }

    fn scan_for(&self, blake3: &str) -> Result<Option<PathBuf>> {
        for entry in self.entries(None)? {
            if entry.retired {
                continue;
            }
            let Ok(digest) = file_blake3(&entry.path) else {
                continue;
            };
            if digest == blake3 {
                return Ok(Some(entry.path));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests;
