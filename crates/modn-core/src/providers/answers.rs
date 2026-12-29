use super::ProviderClient;
use crate::error::{code_of, ErrorCode};
use anyhow::{Context, Result};
use std::cell::{Cell, RefCell};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

const ANSWER_LIMIT: u64 = 8 * 1024 * 1024;
const STALE_LIMIT: Duration = Duration::from_secs(7 * 24 * 60 * 60);

#[derive(Clone, Copy)]
pub(super) enum Use {
    Browse(Duration),
    Install,
}

/// The only way for a [`Provider`](super::Provider) to read an answer.
pub struct ProviderReads<'a> {
    client: &'a ProviderClient<'a>,
    usage: Use,
    stale: Cell<Option<Duration>>,
    stored: RefCell<Vec<PathBuf>>,
}

impl<'a> ProviderReads<'a> {
    pub(super) fn new(client: &'a ProviderClient<'a>, usage: Use) -> Self {
        Self {
            client,
            usage,
            stale: Cell::new(None),
            stored: RefCell::default(),
        }
    }

    /// Read the answer to a `GET` of `url`, from the cache while it is fresh.
    ///
    /// # Errors
    ///
    /// Returns the errors that [`ProviderClient::search`] and
    /// [`ProviderClient::package`] name.
    pub fn get(&self, url: &str) -> Result<Vec<u8>> {
        let path = self.client.answers.join(url_name(url));
        let kept = match self.usage {
            Use::Browse(_) => stored(&path, ANSWER_LIMIT),
            Use::Install => None,
        };
        self.stored.borrow_mut().push(path.clone());
        if let (Use::Browse(fresh), Some((bytes, age))) = (self.usage, &kept) {
            if *age <= fresh {
                return Ok(bytes.clone());
            }
        }
        match self.client.fetch(url, ANSWER_LIMIT) {
            Ok(bytes) => {
                let _ = store(&path, &bytes);
                Ok(bytes)
            }
            Err(error) if code_of(&error) == Some(ErrorCode::ProviderUnavailable) => {
                let (bytes, age) = kept.filter(|(_, age)| *age <= STALE_LIMIT).ok_or(error)?;
                self.stale.set(self.stale.get().max(Some(age)));
                Ok(bytes)
            }
            Err(error) => Err(error),
        }
    }

    pub(super) fn stale(&self) -> Option<Duration> {
        self.stale.get()
    }

    pub(super) fn forget(&self) {
        for path in self.stored.borrow().iter() {
            let _ = fs::remove_file(path);
        }
    }
}

pub(super) fn url_name(url: &str) -> String {
    blake3::hash(url.as_bytes()).to_hex().to_string()
}

pub(super) fn stored(path: &Path, limit: u64) -> Option<(Vec<u8>, Duration)> {
    let metadata = fs::symlink_metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > limit {
        return None;
    }
    let age = metadata.modified().ok()?.elapsed().ok()?;
    Some((fs::read(path).ok()?, age))
}

pub(super) fn store(path: &Path, bytes: &[u8]) -> Result<()> {
    let folder = path.parent().context("missing cache folder")?;
    fs::create_dir_all(folder)?;
    let name = path.file_name().context("missing cache name")?;
    let mut partial = tempfile::Builder::new()
        .prefix(name)
        .suffix(crate::media::PARTIAL_SUFFIX)
        .tempfile_in(folder)?;
    partial.write_all(bytes)?;
    partial.persist(path)?;
    Ok(())
}
