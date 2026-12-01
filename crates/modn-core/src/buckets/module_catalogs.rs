//! Optional `module-catalogs.json` in the official `main` bucket root.
//!
//! The file names the known community buckets that publish game modules, and
//! the games of those modules. It lets a user find a module source for a game.
//! Like `known-buckets.json`, it is metadata only: it never registers, fetches
//! or trusts a bucket. Module trust stays `modn bucket trust-modules`, tied to
//! the pinned signer key.

use super::known::{read_root, KnownBucket};
use super::manifest::valid_id;
use super::store::{bounded_json, BucketStore};
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// File name of the optional module catalog list in the `main` root.
pub(super) const MODULE_CATALOGS_FILE: &str = "module-catalogs.json";
const SCHEMA_VERSION: u32 = 1;
const MAX_GAMES: usize = 64;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    schema_version: u32,
    catalogs: BTreeMap<String, RawCatalog>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCatalog {
    games: Vec<String>,
}

/// A known community bucket that publishes game modules.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ModuleCatalog {
    /// The `known-buckets.json` entry: name, source and signer key ID.
    pub bucket: KnownBucket,
    /// The games whose modules the bucket publishes, in ID order.
    pub games: Vec<String>,
}

/// Validate the optional file of a staged `main` tree against its
/// `known-buckets.json`.
pub(super) fn validate_root(root: &Path) -> Result<()> {
    read(root).map(|_| ())
}

fn read(root: &Path) -> Result<Vec<ModuleCatalog>> {
    let path = root.join(MODULE_CATALOGS_FILE);
    match fs::symlink_metadata(&path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
        Ok(_) => {}
    }
    let raw: RawFile = bounded_json(&path)
        .with_context(|| format!("{MODULE_CATALOGS_FILE} in the main bucket"))?;
    parse(raw, root).with_context(|| format!("{MODULE_CATALOGS_FILE} in the main bucket"))
}

fn parse(raw: RawFile, root: &Path) -> Result<Vec<ModuleCatalog>> {
    if raw.schema_version != SCHEMA_VERSION {
        bail!(
            "schema_version {} is not supported; Modn reads {SCHEMA_VERSION}",
            raw.schema_version
        );
    }
    let known = read_root(root)?;
    let mut catalogs = Vec::with_capacity(raw.catalogs.len());
    for (name, catalog) in raw.catalogs {
        let Some(bucket) = known.get(&name) else {
            bail!("catalog \"{name}\" is not listed in known-buckets.json");
        };
        let games: BTreeSet<String> = catalog.games.iter().cloned().collect();
        if games.is_empty()
            || games.len() > MAX_GAMES
            || games.len() != catalog.games.len()
            || !games.iter().all(|game| valid_id(game))
        {
            bail!("catalog \"{name}\": games must be 1 to {MAX_GAMES} unique game IDs");
        }
        catalogs.push(ModuleCatalog {
            bucket: bucket.clone(),
            games: games.into_iter().collect(),
        });
    }
    Ok(catalogs)
}

impl BucketStore {
    /// The known community buckets that publish game modules, from the
    /// installed `main` copy, in name order; only those for `game` when given.
    ///
    /// # Errors
    ///
    /// Returns an error for a malformed `module-catalogs.json` or
    /// `known-buckets.json`.
    pub fn module_catalogs(&self, game: Option<&str>) -> Result<Vec<ModuleCatalog>> {
        Self::check_registry_root(&self.roots.official_bucket_root())?;
        let mut catalogs = read(&self.roots.official_main())?;
        if let Some(game) = game {
            catalogs.retain(|catalog| catalog.games.iter().any(|id| id == game));
        }
        Ok(catalogs)
    }
}

#[cfg(test)]
#[path = "module_catalogs_tests.rs"]
mod tests;
