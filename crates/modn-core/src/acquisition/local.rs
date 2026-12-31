use super::commit::{CommitError, CommitSpec, Destination, DigestRule, IndexUpdate};
use super::entry_name::{component, extension, named_digest, parse_entry_name, LOCAL_PREFIX};
use super::{ArchiveCache, ArchiveDigest, CacheEntry};
use crate::error::{coded, ErrorCode};
use crate::progress::OperationControl;
use anyhow::{Context, Result};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

pub(crate) struct LocalLabel<'a> {
    pub(crate) game_id: &'a str,
    pub(crate) mod_id: &'a str,
    pub(crate) version: Option<&'a str>,
}

struct Cancellable<'a, R> {
    inner: R,
    control: &'a OperationControl,
}

impl<R: Read> Read for Cancellable<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.control.checkpoint().map_err(io::Error::other)?;
        self.inner.read(buffer)
    }
}

impl ArchiveCache {
    /// List the copies of local archives whose BLAKE3 digest is in `used_digests`.
    ///
    /// Modn cannot download these archives again. `mod_id` selects the same
    /// entries as in [`ArchiveCache::entries`].
    ///
    /// # Errors
    ///
    /// Returns the error of an unreadable cache directory.
    pub fn needed_local_entries(
        &self,
        mod_id: Option<&str>,
        used_digests: &BTreeSet<String>,
    ) -> Result<Vec<CacheEntry>> {
        let mut entries = self.entries(mod_id)?;
        entries.retain(|entry| {
            let name = entry.path.file_name().unwrap_or_default().to_string_lossy();
            entry.local && named_digest(&name).is_some_and(|digest| used_digests.contains(digest))
        });
        Ok(entries)
    }

    pub(crate) fn keep_local(
        &self,
        archive: &Path,
        blake3: &str,
        label: &LocalLabel<'_>,
        control: &OperationControl,
    ) -> Result<()> {
        let digest = ArchiveDigest::new(blake3)?;
        if self.holds(archive) {
            return Ok(());
        }
        let body =
            File::open(archive).with_context(|| format!("cannot read {}", archive.display()))?;
        self.known_entry(&digest)
            .and_then(|known| match known {
                Some(_) => Ok(()),
                None => self.store_local(body, archive, &digest, label, control),
            })
            .with_context(|| {
                format!(
                    "cannot keep a copy of {} in the archive cache {}",
                    archive.display(),
                    self.root.display()
                )
            })
    }

    fn holds(&self, archive: &Path) -> bool {
        let in_root = || -> io::Result<bool> {
            let archive = fs::canonicalize(archive)?;
            Ok(archive.parent() == Some(fs::canonicalize(&self.root)?.as_path()))
        };
        archive
            .file_name()
            .is_some_and(|name| parse_entry_name(&name.to_string_lossy()).is_some())
            && in_root().unwrap_or(false)
    }

    fn store_local(
        &self,
        body: impl Read,
        archive: &Path,
        digest: &ArchiveDigest,
        label: &LocalLabel<'_>,
        control: &OperationControl,
    ) -> Result<()> {
        fs::create_dir_all(&self.root)?;
        let name = entry_name(archive, digest, label);
        let spec = CommitSpec {
            temp_prefix: "local.".to_owned(),
            destination: Destination::Named(name),
            limit: u64::MAX - 1,
            digest: DigestRule::Expected(digest),
            index: IndexUpdate::RecordPin,
        };
        let body = Cancellable {
            inner: body,
            control,
        };
        match self.commit_stream(spec, body) {
            Ok(_) => Ok(()),
            Err(
                CommitError::CreateTemp(source)
                | CommitError::Sync(source)
                | CommitError::Persist { source, .. },
            ) => Err(source.into()),
            Err(CommitError::Copy(error)) => Err(error),
            Err(CommitError::TooLarge { .. } | CommitError::DigestMismatch { .. }) => Err(coded(
                ErrorCode::DigestMismatch,
                "the archive changed during the install",
            )),
        }
    }
}

fn entry_name(archive: &Path, digest: &ArchiveDigest, label: &LocalLabel<'_>) -> String {
    let part = |value: &str, fallback: &str, longest: usize| {
        let mut name = component(value);
        name.truncate(longest);
        if name.is_empty() {
            fallback.to_owned()
        } else {
            name
        }
    };
    let game_id = part(label.game_id, "local", 30);
    let mod_id = part(label.mod_id, "archive", 60);
    let version = part(label.version.unwrap_or_default(), "unknown", 20);
    let file_name = archive.file_name().unwrap_or_default().to_string_lossy();
    format!(
        "{game_id}#{mod_id}#{version}#{LOCAL_PREFIX}{}{}",
        digest.as_str(),
        extension(&file_name)
    )
}

#[cfg(test)]
mod tests;
