//! Collections: curated mod lists that a bucket publishes at
//! `collections/<game-id>/<collection-id>.json`.
//!
//! A collection names mods of its own bucket and game. It has no pins, files,
//! config files or modules: each mod resolves to its current release through
//! normal dependency resolution. A pack, by contrast, is a user's lockfile
//! with exact pins.

use super::manifest::valid_id;
use super::store::bounded_json;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

/// The collection file format version.
pub const COLLECTION_SCHEMA_VERSION: u32 = 1;
/// The most mods one collection may list.
pub const COLLECTION_MOD_LIMIT: usize = 64;
const COLLECTION_LIMIT: usize = 256;
const NAME_LIMIT: usize = 128;
const SUMMARY_LIMIT: usize = 200;
/// The only bucket whose collections Modn suggests.
const SUGGESTING_BUCKET: &str = "main";

/// One collection file.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct Collection {
    /// [`COLLECTION_SCHEMA_VERSION`].
    pub schema_version: u32,
    /// Collection ID; it matches the file name.
    pub id: String,
    /// Game ID; it matches the folder name.
    pub game: String,
    /// Display name.
    pub name: String,
    /// One-line summary.
    pub summary: String,
    /// Mod IDs of the same bucket and game, in display order.
    pub mods: Vec<String>,
    /// Whether the desktop offers this collection on a game's first install.
    /// Modn honors it only in `main`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub suggest_on_first_install: bool,
}

fn one_line(text: &str, limit: usize) -> bool {
    !text.trim().is_empty() && text.chars().count() <= limit && !text.chars().any(char::is_control)
}

impl Collection {
    /// Checks the fields against the file location `<game>/<id>.json`.
    ///
    /// # Errors
    ///
    /// Returns an error for a wrong schema version or location, a bad name or
    /// summary, or a mod list that is empty, too long, repeated or holds an
    /// invalid ID.
    pub fn validate(&self, game: &str, id: &str) -> Result<()> {
        if self.schema_version != COLLECTION_SCHEMA_VERSION {
            bail!(
                "collection {game}/{id} uses schema_version {}; Modn reads version {COLLECTION_SCHEMA_VERSION}",
                self.schema_version
            );
        }
        if self.id != id || self.game != game {
            bail!("collection {game}/{id} disagrees with its file location");
        }
        if !one_line(&self.name, NAME_LIMIT) {
            bail!("collection name must be one line of at most {NAME_LIMIT} characters");
        }
        if !one_line(&self.summary, SUMMARY_LIMIT) {
            bail!("collection summary must be one line of at most {SUMMARY_LIMIT} characters");
        }
        let mut seen = HashSet::new();
        if self.mods.is_empty()
            || self.mods.len() > COLLECTION_MOD_LIMIT
            || !self
                .mods
                .iter()
                .all(|id| valid_id(id) && seen.insert(id.as_str()))
        {
            bail!("collection mods must be 1 to {COLLECTION_MOD_LIMIT} unique mod IDs");
        }
        Ok(())
    }
}

/// A collection with the bucket that publishes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct BucketCollection {
    /// The publishing bucket.
    pub bucket: String,
    /// The collection.
    #[serde(flatten)]
    pub collection: Collection,
}

impl BucketCollection {
    /// A collection of `bucket`.
    #[must_use]
    pub fn new(bucket: String, collection: Collection) -> Self {
        Self { bucket, collection }
    }

    /// Whether Modn may suggest this collection: `main` collections that set
    /// `suggest_on_first_install`. Other buckets never suggest.
    #[must_use]
    pub fn suggests(&self) -> bool {
        self.bucket == SUGGESTING_BUCKET && self.collection.suggest_on_first_install
    }
}

fn real_directory(path: &Path, canonical: &Path) -> Result<()> {
    if fs::symlink_metadata(path)?.file_type().is_symlink()
        || !path.is_dir()
        || !path.canonicalize()?.starts_with(canonical)
    {
        bail!("unsafe bucket directory {}", path.display());
    }
    Ok(())
}

/// Reads and validates `collections/<game-id>/<collection-id>.json` under a
/// bucket root.
pub(super) fn read_collections(root: &Path) -> Result<Vec<Collection>> {
    let folder = root.join("collections");
    match fs::symlink_metadata(&folder) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
        Ok(_) => {}
    }
    let canonical = root.canonicalize()?;
    real_directory(&folder, &canonical)?;
    let mut collections = Vec::new();
    for game in fs::read_dir(&folder)? {
        let game = game?;
        let game_id = game.file_name().to_string_lossy().into_owned();
        if !valid_id(&game_id) || !game.file_type()?.is_dir() {
            bail!("unexpected collection entry {}", game.path().display());
        }
        real_directory(&game.path(), &canonical)?;
        for entry in fs::read_dir(game.path())? {
            let path = entry?.path();
            let kind = fs::symlink_metadata(&path)?.file_type();
            if !kind.is_file() || path.extension().is_none_or(|e| e != "json") {
                bail!("unexpected collection entry {}", path.display());
            }
            let id = path
                .file_stem()
                .context("invalid collection path")?
                .to_string_lossy()
                .into_owned();
            if !valid_id(&id) {
                bail!("invalid collection filename {}", path.display());
            }
            if collections.len() == COLLECTION_LIMIT {
                bail!("bucket collection limit exceeded");
            }
            let collection: Collection =
                bounded_json(&path).with_context(|| format!("collection {game_id}/{id}"))?;
            collection.validate(&game_id, &id)?;
            collections.push(collection);
        }
    }
    collections.sort_by(|left, right| (&left.game, &left.id).cmp(&(&right.game, &right.id)));
    Ok(collections)
}

#[cfg(test)]
#[path = "collection_tests.rs"]
mod tests;
