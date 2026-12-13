use super::{
    api_headers, validate_file_name, validate_id, NexusApiKey, NexusDownloadGrant,
    NexusDownloadUrl, NexusFile, NexusGameDomain, NexusRequest,
};
use crate::acquisition::digest::{copy_blake3, file_blake3};
use crate::acquisition::index::{ArchiveIndex, ArchivePin};
use crate::acquisition::{ArchiveCache, CacheUse, Origin, MAX_DOWNLOAD_BYTES};
use crate::error::{coded, ErrorCode, ResultExt};
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_METADATA_BYTES: u64 = 1024 * 1024;

/// One Nexus Mods file named by game domain, mod ID and file ID, before its
/// file name is known. An `nxm://` link carries exactly this identity, plus
/// an optional download grant for a free account.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct NexusFileRef {
    game_domain: NexusGameDomain,
    mod_id: u64,
    file_id: u64,
}

impl NexusFileRef {
    /// Validate one Nexus file identity.
    pub fn new(game_domain: &str, mod_id: u64, file_id: u64) -> Result<Self> {
        Self::new_with_domain(NexusGameDomain::new(game_domain)?, mod_id, file_id)
    }

    /// Validate one Nexus file identity from an already validated domain,
    /// such as the domain a game module declares.
    pub fn new_with_domain(
        game_domain: NexusGameDomain,
        mod_id: u64,
        file_id: u64,
    ) -> Result<Self> {
        Ok(Self {
            game_domain,
            mod_id: validate_id(mod_id, "mod")?,
            file_id: validate_id(file_id, "file")?,
        })
    }

    /// The Nexus Mods game domain of this file.
    #[must_use]
    pub fn game_domain(&self) -> &NexusGameDomain {
        &self.game_domain
    }

    /// The Nexus Mods mod ID of this file.
    #[must_use]
    pub const fn mod_id(&self) -> u64 {
        self.mod_id
    }

    /// The Nexus Mods file ID of this file.
    #[must_use]
    pub const fn file_id(&self) -> u64 {
        self.file_id
    }

    /// Build the file metadata request for the Nexus API.
    #[must_use]
    pub fn file_metadata_request(&self, api_key: &NexusApiKey) -> NexusRequest {
        NexusRequest {
            url: format!(
                "https://api.nexusmods.com/v1/games/{}/mods/{}/files/{}.json",
                self.game_domain.as_str(),
                self.mod_id,
                self.file_id
            ),
            headers: api_headers(api_key),
        }
    }

    /// Fetch and validate this file's metadata from the Nexus API.
    ///
    /// `fetch` performs the HTTP request and returns its status and body.
    /// The body is limited to 1 MiB. Errors never include the API key.
    ///
    /// # Errors
    ///
    /// Returns an error when Nexus refuses the key, the file is not found,
    /// the response is oversized or malformed, the response names another
    /// file, or the file name is not a supported archive name.
    pub fn fetch_metadata<R: Read>(
        &self,
        api_key: &NexusApiKey,
        fetch: impl FnOnce(&NexusRequest) -> Result<(u16, R)>,
    ) -> Result<NexusFileMetadata> {
        let request = self.file_metadata_request(api_key);
        let (status, body) = fetch(&request)?;
        match status {
            200 => {}
            401 => bail!("Nexus rejected the API key; check it and try again"),
            404 => bail!("Nexus file not found"),
            429 => bail!("Nexus rate limit reached; try again later"),
            status => bail!("Nexus file metadata request failed with HTTP status {status}"),
        }
        let mut bytes = Vec::new();
        body.take(MAX_METADATA_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_METADATA_BYTES {
            bail!("Nexus file metadata response exceeds the 1 MiB size limit");
        }
        let info: FileInfo =
            serde_json::from_slice(&bytes).context("invalid Nexus file metadata response")?;
        if info.file_id != self.file_id || info.mod_id != self.mod_id {
            bail!("Nexus file metadata does not match the requested file");
        }
        let metadata = NexusFileMetadata {
            game_domain: self.game_domain.clone(),
            mod_id: info.mod_id,
            file_id: info.file_id,
            file_name: info.file_name,
            name: info.name,
            version: info.version,
        };
        metadata.file()?;
        Ok(metadata)
    }

    /// Resolve this file and download its archive into the verified cache.
    ///
    /// The file metadata names the archive. The download link request
    /// carries the API key and, for a free account, the `grant` values to
    /// `api.nexusmods.com` only. The archive comes from the validated Nexus
    /// CDN link without the API key header, is limited to
    /// [`MAX_DOWNLOAD_BYTES`], and is stored under the credential-free
    /// `nexus://` cache identity of the file. No return value, error or
    /// cache path carries the API key, the grant values or the signed CDN
    /// query string.
    ///
    /// With [`CacheUse::Reuse`], an entry already stored for this file is
    /// returned when its bytes still match the digest recorded for it, and
    /// no download link or CDN request is made.
    ///
    /// # Errors
    ///
    /// Returns an error when `grant` has expired (`expires <= now`), when
    /// Nexus refuses a request, when the CDN host is not a Nexus host, when
    /// the archive name is not `.zip` or `.7z`, or when the download
    /// exceeds the size limit. A failed call leaves no cache entry.
    #[expect(
        clippy::too_many_arguments,
        reason = "the call keeps the cache, credentials, reuse choice, transport and current time explicit"
    )]
    pub fn acquire<R, A, C>(
        &self,
        cache: &ArchiveCache,
        api_key: &NexusApiKey,
        grant: Option<&NexusDownloadGrant>,
        cache_use: CacheUse,
        now: u64,
        fetch_api: &mut A,
        open_cdn: impl FnOnce(&NexusDownloadUrl) -> Result<C>,
    ) -> Result<UncatalogedNexus>
    where
        A: FnMut(&NexusRequest) -> Result<(u16, R)>,
        R: Read,
        C: Read,
    {
        self.acquire_limited(
            cache,
            api_key,
            grant,
            cache_use,
            now,
            MAX_DOWNLOAD_BYTES,
            fetch_api,
            open_cdn,
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the call keeps the cache, credentials, reuse choice, transport, current time and size limit explicit"
    )]
    fn acquire_limited<R, A, C>(
        &self,
        cache: &ArchiveCache,
        api_key: &NexusApiKey,
        grant: Option<&NexusDownloadGrant>,
        cache_use: CacheUse,
        now: u64,
        limit: u64,
        fetch_api: &mut A,
        open_cdn: impl FnOnce(&NexusDownloadUrl) -> Result<C>,
    ) -> Result<UncatalogedNexus>
    where
        A: FnMut(&NexusRequest) -> Result<(u16, R)>,
        R: Read,
        C: Read,
    {
        if grant.is_some_and(|grant| grant.expires() <= now) {
            bail!("Nexus nxm link has expired; get a new link from Nexus");
        }
        let metadata = self.fetch_metadata(api_key, |request| fetch_api(request))?;
        let file = metadata.file()?;
        let mod_id = self.mod_id.to_string();
        let version = metadata
            .version()
            .filter(|version| !version.is_empty())
            .map_or_else(|| format!("file-{}", self.file_id), str::to_owned);
        let path = cache.entry_path(
            self.game_domain.as_str(),
            &mod_id,
            &version,
            &file.cache_url(),
        );
        if cache_use == CacheUse::Reuse {
            if let Some(blake3) = cached_uncataloged(cache, &path)? {
                return Ok(UncatalogedNexus {
                    metadata,
                    path,
                    blake3,
                    origin: Origin::Cache,
                });
            }
        }
        let link = file.resolve(api_key, grant, |request| fetch_api(request))?;
        fs::create_dir_all(cache.root())
            .with_context(|| format!("cannot create cache directory {}", cache.root().display()))?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let mut partial = tempfile::Builder::new()
            .prefix(&format!("{name}."))
            .suffix(".download")
            .tempfile_in(cache.root())?;
        let body = open_cdn(&link)
            .context("Nexus CDN download failed")
            .code(ErrorCode::DownloadFailed)?;
        let (bytes, actual) = copy_blake3(body, partial.as_file_mut(), limit)
            .context("Nexus CDN download failed")
            .code(ErrorCode::DownloadFailed)?;
        if bytes > limit {
            return Err(coded(
                ErrorCode::DownloadFailed,
                format!("download exceeds {limit} bytes"),
            ));
        }
        partial.as_file().sync_all()?;
        partial
            .persist(&path)
            .with_context(|| format!("cannot store cache entry {}", path.display()))?;
        if let (Some(pin), Some(name)) = (ArchivePin::blake3(&actual), path.file_name()) {
            ArchiveIndex::record(cache.root(), pin, name.to_string_lossy().into_owned());
        }
        Ok(UncatalogedNexus {
            metadata,
            path,
            blake3: actual,
            origin: Origin::Download,
        })
    }
}

/// Metadata of one Nexus Mods file, as the file info endpoint reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct NexusFileMetadata {
    game_domain: NexusGameDomain,
    mod_id: u64,
    file_id: u64,
    file_name: String,
    name: Option<String>,
    version: Option<String>,
}

impl NexusFileMetadata {
    /// The Nexus Mods game domain of this file.
    #[must_use]
    pub fn game_domain(&self) -> &NexusGameDomain {
        &self.game_domain
    }

    /// The Nexus Mods mod ID of this file.
    #[must_use]
    pub const fn mod_id(&self) -> u64 {
        self.mod_id
    }

    /// The Nexus Mods file ID of this file.
    #[must_use]
    pub const fn file_id(&self) -> u64 {
        self.file_id
    }

    /// The exact archive file name Nexus reports for this file.
    #[must_use]
    pub fn file_name(&self) -> &str {
        &self.file_name
    }

    /// The display name Nexus reports for this file, when it reports one.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The version Nexus reports for this file, when it reports one.
    #[must_use]
    pub fn version(&self) -> Option<&str> {
        self.version.as_deref()
    }

    /// The pinned Nexus file selector for this metadata.
    ///
    /// # Errors
    ///
    /// Returns an error when the file name is invalid or is not a `.zip` or
    /// `.7z` archive. A `.rar` archive is refused.
    pub fn file(&self) -> Result<NexusFile> {
        validate_archive_extension(&self.file_name)?;
        NexusFile::new(
            self.game_domain.as_str(),
            self.mod_id,
            self.file_id,
            &self.file_name,
        )
    }
}

/// One uncataloged Nexus archive fetched into the verified cache.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct UncatalogedNexus {
    /// The metadata Nexus reported for the fetched file.
    pub metadata: NexusFileMetadata,
    /// The verified cache entry holding the archive bytes.
    pub path: PathBuf,
    /// The BLAKE3 digest Modn computed over the archive bytes.
    pub blake3: String,
    /// Whether the entry came from the cache or from this download.
    pub origin: Origin,
}

#[derive(Deserialize)]
struct FileInfo {
    file_id: u64,
    mod_id: u64,
    file_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    version: Option<String>,
}

fn validate_archive_extension(file_name: &str) -> Result<()> {
    validate_file_name(file_name)?;
    let lower = file_name.to_ascii_lowercase();
    if lower.ends_with(".rar") {
        bail!("Nexus package archives must be .zip or .7z; .rar is not supported");
    }
    if !lower.ends_with(".zip") && !lower.ends_with(".7z") {
        bail!("Nexus archives must be .zip or .7z");
    }
    Ok(())
}

fn cached_uncataloged(cache: &ArchiveCache, path: &Path) -> Result<Option<String>> {
    if !path.is_file() {
        return Ok(None);
    }
    let digest = file_blake3(path)?;
    let Some(pin) = ArchivePin::blake3(&digest) else {
        return Ok(None);
    };
    let Some(index) = ArchiveIndex::read(cache.root()) else {
        return Ok(None);
    };
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    Ok(index
        .file_name(&pin)
        .is_some_and(|recorded| recorded == name)
        .then_some(digest))
}

#[cfg(test)]
mod tests;
