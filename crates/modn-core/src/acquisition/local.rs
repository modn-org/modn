use super::commit::{CommitError, CommitSpec, Destination, DigestRule, IndexUpdate};
use super::digest::reader_blake3;
use super::entry_name::{component, named_digest, parse_entry_name, LOCAL_PREFIX};
use super::{ArchiveCache, ArchiveDigest, CacheEntry};
use crate::error::{coded, ErrorCode};
use crate::progress::{OperationControl, ProgressEvent};
use anyhow::{Context, Result};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;
use std::time::{Duration, Instant};

const REPORT_EVERY: Duration = Duration::from_secs(5);
const LONGEST_MOD_ID: usize = 60;

pub(crate) struct LocalLabel<'a> {
    pub(crate) game_id: &'a str,
    pub(crate) mod_id: &'a str,
    pub(crate) version: Option<&'a str>,
    pub(crate) package: Option<String>,
}

struct Reported<'a, R> {
    inner: R,
    control: &'a OperationControl,
    package: Option<&'a str>,
    interval: Duration,
    last: Instant,
}

impl<'a, R> Reported<'a, R> {
    fn new(inner: R, control: &'a OperationControl, label: &'a LocalLabel<'_>) -> Self {
        Self {
            inner,
            control,
            package: label.package.as_deref(),
            interval: REPORT_EVERY,
            last: Instant::now(),
        }
    }
}

impl<R: Read> Read for Reported<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.control.checkpoint().map_err(io::Error::other)?;
        if self.last.elapsed() >= self.interval {
            self.last = Instant::now();
            self.control
                .advance(ProgressEvent::Extract {
                    package: self.package.map(str::to_owned),
                })
                .map_err(io::Error::other)?;
        }
        self.inner.read(buffer)
    }
}

impl ArchiveCache {
    /// Remove `entries`, which [`ArchiveCache::entries`] listed.
    ///
    /// # Errors
    ///
    /// Returns the error of the first entry that cannot be removed.
    pub fn remove_entries(&self, entries: &[CacheEntry]) -> Result<()> {
        for entry in entries {
            fs::remove_file(&entry.path)
                .with_context(|| format!("cannot remove {}", entry.path.display()))?;
        }
        Ok(())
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
        self.has_local(&digest, label, control)
            .and_then(|kept| {
                if kept {
                    return Ok(());
                }
                self.store_local(body, archive, &digest, label, control)
            })
            .with_context(|| {
                format!(
                    "cannot keep a copy of {} in the archive cache {}",
                    archive.display(),
                    self.root.display()
                )
            })
    }

    fn has_local(
        &self,
        digest: &ArchiveDigest,
        label: &LocalLabel<'_>,
        control: &OperationControl,
    ) -> Result<bool> {
        for entry in self.entries(None)? {
            if entry.local_digest().as_deref() != Some(digest.as_str()) {
                continue;
            }
            let Some(copy) = open_regular(&entry.path)? else {
                continue;
            };
            if reader_blake3(Reported::new(copy, control, label))? == digest.as_str() {
                return Ok(true);
            }
        }
        Ok(false)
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
            index: IndexUpdate::None,
        };
        let body = Reported::new(body, control, label);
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

impl CacheEntry {
    /// Whether this is a copy of a local archive whose BLAKE3 digest is in `used_digests`.
    ///
    /// Modn may not be able to download such an archive again.
    #[must_use]
    pub fn is_needed_copy(&self, used_digests: &BTreeSet<String>) -> bool {
        self.local_digest()
            .is_some_and(|digest| used_digests.contains(&digest))
    }

    fn local_digest(&self) -> Option<String> {
        let name = self.path.file_name()?.to_str()?;
        named_digest(name).filter(|_| self.local).map(str::to_owned)
    }
}

pub(super) fn local_mod_id(mod_id: &str) -> String {
    let mut name = component(mod_id);
    name.truncate(LONGEST_MOD_ID);
    name
}

/// `None` when `path` is not a regular file, or another process removed it.
fn open_regular(path: &Path) -> io::Result<Option<File>> {
    let opened = fs::symlink_metadata(path)
        .and_then(|metadata| metadata.is_file().then(|| File::open(path)).transpose());
    match opened {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        opened => opened,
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
    let mod_id = part(label.mod_id, "archive", LONGEST_MOD_ID);
    let version = part(label.version.unwrap_or_default(), "unknown", 20);
    let extension = archive.extension().unwrap_or_default().to_string_lossy();
    format!(
        "{game_id}#{mod_id}#{version}#{LOCAL_PREFIX}{}.{}",
        digest.as_str(),
        component(&extension)
    )
}

#[cfg(test)]
mod tests;
