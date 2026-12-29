//! Pinned catalog media in the cache.
//!
//! A package manifest pins each image by BLAKE3 and size. Modn downloads an
//! image only when a front end asks for it, verifies the size and the pin,
//! and stores it at `<cache>/media/<blake3>`. A front end reads the verified
//! file from the cache and never fetches the URL itself.

use crate::acquisition::{SourcePolicy, SourceTransport};
use crate::buckets::{Media, MEDIA_FILE_LIMIT};
use crate::error::{coded, ErrorCode};
use anyhow::{Context, Result};
use blake3::Hasher;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The cache folder for media, inside the archive cache root.
pub const MEDIA_FOLDER: &str = "media";

/// The size that [`MediaCache::prune`] keeps the media cache under, in bytes.
pub const MEDIA_CACHE_LIMIT: u64 = 256 * 1024 * 1024;

/// The image types a front end may show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MediaType {
    /// `image/png`.
    Png,
    /// `image/jpeg`.
    Jpeg,
    /// `image/webp`.
    Webp,
    /// `image/gif`.
    Gif,
}

impl MediaType {
    /// The type of `bytes`, read from its signature, or `None` for another
    /// format.
    #[must_use]
    pub fn sniff(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(Self::Png)
        } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
            Some(Self::Jpeg)
        } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            Some(Self::Webp)
        } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
            Some(Self::Gif)
        } else {
            None
        }
    }

    /// The MIME type.
    #[must_use]
    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
            Self::Gif => "image/gif",
        }
    }
}

const PARTIAL_SUFFIX: &str = ".partial";
const ABANDONED_PARTIAL_AGE: Duration = Duration::from_secs(60 * 60);

/// One verified media file in the cache.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct CachedMedia {
    /// The verified file.
    pub path: PathBuf,
    /// The image type of the file.
    pub media_type: MediaType,
}

/// The media cache under one cache root.
#[derive(Clone, Debug)]
pub struct MediaCache {
    root: PathBuf,
}

impl MediaCache {
    /// The media cache inside the archive cache root `cache_root`.
    #[must_use]
    pub fn new(cache_root: &Path) -> Self {
        Self {
            root: cache_root.join(MEDIA_FOLDER),
        }
    }

    /// The cache path of `media`.
    ///
    /// The path is only a name: [`cached`](Self::cached) and
    /// [`fetch`](Self::fetch) refuse a pin that is not one BLAKE3 digest.
    #[must_use]
    pub fn path(&self, media: &Media) -> PathBuf {
        self.root.join(&media.blake3)
    }

    fn checked_path(&self, media: &Media) -> Option<PathBuf> {
        if !valid_pin(&media.blake3) || media.size == 0 || media.size > MEDIA_FILE_LIMIT {
            return None;
        }
        Some(self.root.join(&media.blake3))
    }

    /// The cached file of `media`, when it exists and still matches its pin.
    ///
    /// A pin that is not one BLAKE3 digest and a size outside
    /// `1..=MEDIA_FILE_LIMIT` describe no cache entry, so they report no hit.
    ///
    /// # Errors
    ///
    /// Returns an error when an existing cache file cannot be read.
    pub fn cached(&self, media: &Media) -> Result<Option<CachedMedia>> {
        let Some(path) = self.checked_path(media) else {
            return Ok(None);
        };
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            return Ok(None);
        };
        if !metadata.is_file() || metadata.len() != media.size {
            return Ok(None);
        }
        let bytes = fs::read(&path).with_context(|| format!("cannot read {}", path.display()))?;
        if blake3::hash(&bytes).to_hex().as_str() != media.blake3 {
            return Ok(None);
        }
        Ok(MediaType::sniff(&bytes).map(|media_type| CachedMedia { path, media_type }))
    }

    /// The verified file of `media`, downloaded through `transport` when the
    /// cache does not hold it.
    ///
    /// # Errors
    ///
    /// Returns `DOWNLOAD_FAILED` when the source fails, `MEDIA_INVALID` when
    /// the pin is not one BLAKE3 digest, the size is not between one byte and
    /// the file limit, or the body is larger or smaller than the declared size
    /// or is not a supported image, and `DIGEST_MISMATCH` when the bytes miss
    /// the pin. No unverified bytes stay in the cache.
    pub fn fetch(
        &self,
        media: &Media,
        transport: &dyn SourceTransport,
        policy: &SourcePolicy,
    ) -> Result<CachedMedia> {
        let Some(path) = self.checked_path(media) else {
            return Err(coded(
                ErrorCode::MediaInvalid,
                "media pin must be 64 lowercase hex characters and its size between 1 and the file limit",
            ));
        };
        if let Some(cached) = self.cached(media)? {
            mark_used(&cached.path);
            return Ok(cached);
        }
        let body = transport.open(&media.url, policy).map_err(|error| {
            coded(
                ErrorCode::DownloadFailed,
                format!("media download failed: {}: {error}", media.url),
            )
        })?;
        fs::create_dir_all(&self.root)
            .with_context(|| format!("cannot create {}", self.root.display()))?;
        let mut partial = tempfile::Builder::new()
            .prefix(&media.blake3)
            .suffix(PARTIAL_SUFFIX)
            .tempfile_in(&self.root)
            .with_context(|| format!("cannot write in {}", self.root.display()))?;
        let media_type = write_verified(body.reader, partial.as_file_mut(), media)?;
        if let Err(error) = partial.persist(&path) {
            return match self.cached(media)? {
                Some(cached) => Ok(cached),
                None => Err(error).with_context(|| format!("cannot store {}", path.display())),
            };
        }
        Ok(CachedMedia { path, media_type })
    }

    /// Removes the images that were used longest ago until they hold at most
    /// `limit` bytes. Also removes partial downloads older than one hour.
    ///
    /// Only names that [`fetch`](Self::fetch) writes count. Any other file in
    /// the folder stays.
    ///
    /// # Errors
    ///
    /// Returns an error when the cache folder exists and cannot be read.
    pub fn prune(&self, limit: u64) -> Result<()> {
        let entries = match fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => {
                return Err(error).with_context(|| format!("cannot read {}", self.root.display()))
            }
        };
        let mut files = Vec::new();
        for entry in entries {
            let entry = entry.with_context(|| format!("cannot read {}", self.root.display()))?;
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if !metadata.is_file() {
                continue;
            }
            let used = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if valid_pin(&name) {
                files.push((used, metadata.len(), entry.path()));
            } else if is_partial(&name)
                && used.elapsed().is_ok_and(|age| age > ABANDONED_PARTIAL_AGE)
            {
                let _ = fs::remove_file(entry.path());
            }
        }
        let mut total: u64 = files.iter().map(|(_, bytes, _)| bytes).sum();
        files.sort();
        for (_, bytes, path) in files {
            if total <= limit {
                break;
            }
            if fs::remove_file(&path).is_ok() {
                total -= bytes;
            }
        }
        Ok(())
    }
}

fn mark_used(path: &Path) {
    if let Ok(file) = OpenOptions::new().write(true).open(path) {
        let _ = file.set_modified(SystemTime::now());
    }
}

fn is_partial(name: &str) -> bool {
    name.ends_with(PARTIAL_SUFFIX) && name.get(..64).is_some_and(valid_pin)
}

/// Download the image at `url` and compute the catalog entry that pins it.
///
/// Nothing is written to a cache or a manifest.
///
/// # Errors
///
/// Returns `DOWNLOAD_FAILED` when the source fails, and `MEDIA_INVALID` when
/// the body is empty, exceeds [`MEDIA_FILE_LIMIT`] or is not a supported image.
pub fn pin_media(
    url: &str,
    transport: &dyn SourceTransport,
    policy: &SourcePolicy,
) -> Result<(Media, MediaType)> {
    let failed = |error: &dyn std::fmt::Display| {
        coded(
            ErrorCode::DownloadFailed,
            format!("media download failed: {url}: {error}"),
        )
    };
    let body = transport.open(url, policy).map_err(|e| failed(&e))?;
    let mut bytes = Vec::new();
    body.reader
        .take(MEDIA_FILE_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| failed(&e))?;
    let size = bytes.len() as u64;
    if size > MEDIA_FILE_LIMIT {
        return Err(coded(
            ErrorCode::MediaInvalid,
            format!("media from {url} is larger than {MEDIA_FILE_LIMIT} bytes"),
        ));
    }
    let media_type = MediaType::sniff(&bytes).ok_or_else(|| not_an_image(url))?;
    let blake3 = blake3::hash(&bytes).to_hex().to_string();
    Ok((Media::new(url.to_owned(), blake3, size), media_type))
}

fn not_an_image(url: &str) -> anyhow::Error {
    coded(
        ErrorCode::MediaInvalid,
        format!("media from {url} is not a PNG, JPEG, WebP or GIF image"),
    )
}

fn valid_pin(pin: &str) -> bool {
    pin.len() == 64
        && pin
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn write_verified(body: Box<dyn Read>, output: &mut File, media: &Media) -> Result<MediaType> {
    let mut reader = body.take(media.size + 1);
    let mut hasher = Hasher::new();
    let mut head = Vec::new();
    let mut buffer = vec![0; 64 * 1024];
    let mut total: u64 = 0;
    loop {
        let read = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => {
                return Err(coded(
                    ErrorCode::DownloadFailed,
                    format!("media download failed: {}: {error}", media.url),
                ))
            }
        };
        total += read as u64;
        if total > media.size {
            return Err(coded(
                ErrorCode::MediaInvalid,
                format!("media from {} is larger than its declared size", media.url),
            ));
        }
        if head.len() < 16 {
            head.extend_from_slice(&buffer[..read.min(16 - head.len())]);
        }
        hasher.update(&buffer[..read]);
        output.write_all(&buffer[..read])?;
    }
    if total != media.size {
        return Err(coded(
            ErrorCode::MediaInvalid,
            format!("media from {} is smaller than its declared size", media.url),
        ));
    }
    let actual = hasher.finalize().to_hex().to_string();
    if actual != media.blake3 {
        return Err(coded(
            ErrorCode::DigestMismatch,
            format!(
                "media from {} does not match its pin (expected {}, actual {actual})",
                media.url, media.blake3
            ),
        ));
    }
    let media_type = MediaType::sniff(&head).ok_or_else(|| not_an_image(&media.url))?;
    output.sync_all()?;
    Ok(media_type)
}

#[cfg(test)]
#[path = "media_tests.rs"]
mod tests;
