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
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// The cache folder for media, inside the archive cache root.
pub const MEDIA_FOLDER: &str = "media";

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
        let partial = self.root.join(format!("{}.partial", media.blake3));
        let result = write_verified(body.reader, &partial, media);
        let media_type = match result {
            Ok(media_type) => media_type,
            Err(error) => {
                let _ = fs::remove_file(&partial);
                return Err(error);
            }
        };
        fs::rename(&partial, &path).with_context(|| format!("cannot store {}", path.display()))?;
        Ok(CachedMedia { path, media_type })
    }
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

fn write_verified(body: Box<dyn Read>, partial: &Path, media: &Media) -> Result<MediaType> {
    let mut reader = body.take(media.size + 1);
    let mut output = File::create(partial)?;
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
