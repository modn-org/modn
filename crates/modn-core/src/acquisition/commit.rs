use super::digest::copy_blake3;
use super::index::{ArchiveIndex, ArchivePin};
use super::{ArchiveCache, ArchiveDigest};
use std::io::{self, Read};
use std::path::PathBuf;

pub(crate) enum DigestRule<'a> {
    Expected(&'a ArchiveDigest),
    Computed,
}

pub(crate) enum Destination {
    Named(String),
    Prefixed { prefix: String, extension: String },
}

pub(crate) enum IndexUpdate {
    RecordPin,
    None,
}

pub(crate) struct CommitSpec<'a> {
    pub(crate) destination: Destination,
    pub(crate) limit: u64,
    pub(crate) digest: DigestRule<'a>,
    pub(crate) index: IndexUpdate,
    pub(crate) temp_prefix: String,
}

#[derive(Debug)]
pub(crate) struct Committed {
    pub(crate) path: PathBuf,
    pub(crate) blake3: String,
}

#[derive(Debug)]
pub(crate) enum CommitError {
    CreateTemp(io::Error),
    Copy(anyhow::Error),
    TooLarge { limit: u64 },
    DigestMismatch { expected: String, actual: String },
    Sync(io::Error),
    Persist { path: PathBuf, source: io::Error },
}

impl ArchiveCache {
    pub(crate) fn commit_stream<R: Read>(
        &self,
        spec: CommitSpec<'_>,
        source: R,
    ) -> std::result::Result<Committed, CommitError> {
        let mut partial = tempfile::Builder::new()
            .prefix(&spec.temp_prefix)
            .suffix(".download")
            .tempfile_in(&self.root)
            .map_err(CommitError::CreateTemp)?;
        let (bytes, actual) =
            copy_blake3(source, partial.as_file_mut(), spec.limit).map_err(CommitError::Copy)?;
        if bytes > spec.limit {
            return Err(CommitError::TooLarge { limit: spec.limit });
        }
        if let DigestRule::Expected(expected) = spec.digest {
            if actual != expected.as_str() {
                return Err(CommitError::DigestMismatch {
                    expected: expected.as_str().to_owned(),
                    actual,
                });
            }
        }
        let name = match spec.destination {
            Destination::Named(name) => name,
            Destination::Prefixed { prefix, extension } => {
                format!("{prefix}{actual}{extension}")
            }
        };
        let path = self.root.join(&name);
        partial.as_file().sync_all().map_err(CommitError::Sync)?;
        partial
            .persist(&path)
            .map_err(|error| CommitError::Persist {
                path: path.clone(),
                source: error.error,
            })?;
        if matches!(spec.index, IndexUpdate::RecordPin) {
            if let Some(pin) = ArchivePin::blake3(&actual) {
                ArchiveIndex::record(&self.root, pin, name);
            }
        }
        Ok(Committed {
            path,
            blake3: actual,
        })
    }
}

#[cfg(test)]
mod tests;
