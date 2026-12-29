use super::answers::{store, stored, url_name};
use super::ProviderClient;
use crate::buckets::MEDIA_FILE_LIMIT;
use crate::error::{code_of, coded, ErrorCode};
use crate::media::MediaType;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::time::Duration;

const IMAGE_FRESH: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// One provider image in the cache.
///
/// It has no pin. Modn checks only that it is a small image of a known type.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ProviderImage {
    /// The BLAKE3 digest of the image URL, which names the image to a front
    /// end.
    pub id: String,
    /// The file in the cache.
    pub path: PathBuf,
    /// The image type of the file.
    pub media_type: MediaType,
}

impl ProviderClient<'_> {
    /// The image at `url`, from the cache for 7 days. A failed provider leaves
    /// the older image in use.
    ///
    /// # Errors
    ///
    /// Returns `MEDIA_INVALID` when the file is not an image that Modn shows,
    /// and otherwise the errors of [`search`](Self::search).
    pub fn image(&self, url: &str) -> Result<ProviderImage> {
        let id = url_name(url);
        let path = self.images.join(&id);
        let kept = stored_image(&path);
        let image = |media_type| ProviderImage {
            id: id.clone(),
            path: path.clone(),
            media_type,
        };
        if let Some((media_type, _)) = kept.filter(|(_, age)| *age <= IMAGE_FRESH) {
            return Ok(image(media_type));
        }
        let bytes = match self.fetch(url, MEDIA_FILE_LIMIT) {
            Ok(bytes) => bytes,
            Err(error) => {
                let unavailable = code_of(&error) == Some(ErrorCode::ProviderUnavailable);
                return match kept.filter(|_| unavailable) {
                    Some((media_type, _)) => Ok(image(media_type)),
                    None => Err(error),
                };
            }
        };
        let media_type = MediaType::sniff(&bytes).ok_or_else(|| {
            coded(
                ErrorCode::MediaInvalid,
                format!(
                    "an image from {} is not a PNG, JPEG, WebP or GIF image",
                    self.provider.name()
                ),
            )
        })?;
        if let Err(error) = store(&path, &bytes) {
            return match stored_image(&path) {
                Some((media_type, _)) => Ok(image(media_type)),
                None => Err(error).with_context(|| format!("cannot store {}", path.display())),
            };
        }
        Ok(image(media_type))
    }
}

fn stored_image(path: &Path) -> Option<(MediaType, Duration)> {
    let (bytes, age) = stored(path, MEDIA_FILE_LIMIT)?;
    Some((MediaType::sniff(&bytes)?, age))
}
