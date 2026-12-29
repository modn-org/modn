use super::{valid_id, PackageManifest};
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// The largest media file Modn downloads, in bytes.
pub const MEDIA_FILE_LIMIT: u64 = 8 * 1024 * 1024;
/// The largest total media size of one package release, in bytes.
pub const MEDIA_MOD_LIMIT: u64 = 32 * 1024 * 1024;
/// The most media entries one package release may declare.
pub const MEDIA_COUNT_LIMIT: usize = 16;

const SUMMARY_LIMIT: usize = 200;
const DESCRIPTION_LIMIT: usize = 8 * 1024;
const AUTHOR_LIMIT: usize = 64;
const AUTHOR_COUNT_LIMIT: usize = 16;
const TAG_LIMIT: usize = 32;
const TAG_COUNT_LIMIT: usize = 16;

/// One image a catalog shows for a package, pinned like an archive.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct Media {
    /// The HTTPS URL of the file.
    pub url: String,
    /// BLAKE3 pin of the file, 64 lowercase hex characters.
    pub blake3: String,
    /// The exact file size in bytes.
    pub size: u64,
}

impl Media {
    /// A media entry.
    #[must_use]
    pub fn new(url: String, blake3: String, size: u64) -> Self {
        Self { url, blake3, size }
    }

    pub(in crate::buckets) fn validate(&self) -> Result<()> {
        if !super::validation::valid_https(&self.url) {
            bail!("media URL must be HTTPS");
        }
        if !PackageManifest::valid_digest(&self.blake3) {
            bail!("media blake3 must be 64 lowercase hex characters");
        }
        if self.size == 0 || self.size > MEDIA_FILE_LIMIT {
            bail!("media size must be between 1 and {MEDIA_FILE_LIMIT} bytes");
        }
        Ok(())
    }
}

fn single_line(text: &str) -> bool {
    !text.trim().is_empty() && !text.chars().any(char::is_control)
}

impl PackageManifest {
    pub(super) fn validate_presentation(&self) -> Result<()> {
        if let Some(summary) = &self.summary {
            if summary.chars().count() > SUMMARY_LIMIT || !single_line(summary) {
                bail!("package summary must be one line of at most {SUMMARY_LIMIT} characters");
            }
        }
        if let Some(description) = &self.description {
            if description.trim().is_empty()
                || description.len() > DESCRIPTION_LIMIT
                || description
                    .chars()
                    .any(|c| c.is_control() && c != '\n' && c != '\t')
            {
                bail!("package description must be non-empty text of at most {DESCRIPTION_LIMIT} bytes");
            }
        }
        let mut authors = HashSet::new();
        if self.authors.len() > AUTHOR_COUNT_LIMIT
            || !self.authors.iter().all(|author| {
                author.chars().count() <= AUTHOR_LIMIT
                    && single_line(author)
                    && authors.insert(author)
            })
        {
            bail!("package authors must be at most {AUTHOR_COUNT_LIMIT} unique names of at most {AUTHOR_LIMIT} characters");
        }
        let mut tags = HashSet::new();
        if self.tags.len() > TAG_COUNT_LIMIT
            || !self
                .tags
                .iter()
                .all(|tag| tag.len() <= TAG_LIMIT && valid_id(tag) && tags.insert(tag))
        {
            bail!("package tags must be at most {TAG_COUNT_LIMIT} unique lowercase ids of at most {TAG_LIMIT} characters");
        }
        for (field, date) in [
            ("released_on", &self.released_on),
            ("listed_on", &self.listed_on),
        ] {
            if date.as_ref().is_some_and(|date| !super::valid_date(date)) {
                bail!("package {field} must be a calendar day such as 2026-12-29");
            }
        }
        self.validate_media()
    }

    fn validate_media(&self) -> Result<()> {
        if self.media.len() > MEDIA_COUNT_LIMIT {
            bail!("a package may declare at most {MEDIA_COUNT_LIMIT} media files");
        }
        let mut pins = HashSet::new();
        let mut total: u64 = 0;
        for media in &self.media {
            media.validate()?;
            if !pins.insert(&media.blake3) {
                bail!("media files must be distinct");
            }
            total = total.saturating_add(media.size);
        }
        if total > MEDIA_MOD_LIMIT {
            bail!("package media must total at most {MEDIA_MOD_LIMIT} bytes");
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "presentation_tests.rs"]
mod tests;
