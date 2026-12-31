use super::{ProviderClient, ProviderRelease};
use crate::acquisition::{
    provider_archive_prefix, ArchiveCache, ArchiveDigest, CommitError, CommitSpec, Destination,
    DigestRule, IndexUpdate, Origin, SourcePolicy, MAX_DOWNLOAD_BYTES,
};
use crate::error::{coded, ErrorCode};
use crate::progress::DownloadReader;
use anyhow::{Context, Result};
use std::fs;
use std::path::PathBuf;

const EXTENSION: &str = ".zip";

/// The archive of one provider release in the cache.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ProviderArchive {
    /// The cache entry.
    pub path: PathBuf,
    /// BLAKE3 digest that Modn computed.
    pub blake3: String,
    /// Whether this call downloaded the archive.
    pub origin: Origin,
}

impl ProviderClient<'_> {
    /// Return the archive of `release` from `cache`, or download it once.
    ///
    /// The provider publishes no digest that Modn trusts. `pin` is the digest
    /// that Modn recorded for this exact version before; without one, the
    /// cached bytes or the first download count. Every redirect must stay on a
    /// host of the provider.
    ///
    /// # Errors
    ///
    /// Returns `DIGEST_MISMATCH` when the provider now sends other bytes than
    /// `pin`, `PROVIDER_UNAVAILABLE` when it does not answer, `MOD_NOT_FOUND`
    /// when it has no such file, `DOWNLOAD_FAILED` for a broken or too large
    /// download, and `CANCELLED` after a cancel. A
    /// failed call leaves no cache entry.
    pub fn download(
        &self,
        cache: &ArchiveCache,
        release: &ProviderRelease,
        pin: Option<&ArchiveDigest>,
    ) -> Result<ProviderArchive> {
        let (package, version) = (release.package.as_str(), release.version.as_str());
        let prefix = provider_archive_prefix(self.provider.id(), package, version);
        let cached = match pin {
            Some(pin) => cache
                .cached_package_pin(None, pin.as_str())?
                .map(|path| (path, pin.as_str().to_owned())),
            None => cache.cached_prefixed(&prefix, EXTENSION, Some(MAX_DOWNLOAD_BYTES))?,
        };
        if let Some((path, blake3)) = cached {
            return Ok(ProviderArchive {
                path,
                blake3,
                origin: Origin::Cache,
            });
        }
        fs::create_dir_all(cache.root())
            .with_context(|| format!("cannot create cache directory {}", cache.root().display()))?;
        let name = format!("{package} {version}");
        let body = self.open(&release.download_url, || Ok(SourcePolicy::default()))?;
        let reader = DownloadReader::new(
            body.reader,
            body.total.or(release.size),
            Some(name.clone()),
            self.control().clone(),
        )
        .map_err(|_| coded(ErrorCode::Cancelled, "cancelled"))?;
        let spec = CommitSpec {
            destination: Destination::Prefixed {
                prefix: prefix.clone(),
                extension: EXTENSION.to_owned(),
            },
            limit: MAX_DOWNLOAD_BYTES,
            digest: pin.map_or(DigestRule::Computed, DigestRule::Expected),
            index: IndexUpdate::RecordPin,
            temp_prefix: prefix,
        };
        let site = self.provider.name();
        let committed = cache.commit_stream(spec, reader).map_err(|error| {
            let failed = |detail: String| {
                coded(ErrorCode::DownloadFailed, format!("cannot download {name} from {site}: {detail}"))
            };
            match error {
                CommitError::Copy(_) if self.control().checkpoint().is_err() => {
                    coded(ErrorCode::Cancelled, "cancelled")
                }
                CommitError::Copy(error) => failed(format!("{error:#}")),
                CommitError::TooLarge { limit } => failed(format!("it is larger than {limit} bytes")),
                CommitError::DigestMismatch { expected, actual } => coded(
                    ErrorCode::DigestMismatch,
                    format!(
                        "{site} now sends other bytes for {name} than the first time, so Modn refuses them\nExpected: {expected}\nActual:   {actual}"
                    ),
                ),
                CommitError::CreateTemp(error) | CommitError::Sync(error) => failed(error.to_string()),
                CommitError::Persist { path, source } => {
                    failed(format!("cannot store {}: {source}", path.display()))
                }
            }
        })?;
        Ok(ProviderArchive {
            path: committed.path,
            blake3: committed.blake3,
            origin: Origin::Download,
        })
    }
}
