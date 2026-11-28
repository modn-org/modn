//! Pack lockfiles: the catalog packages of one installation with their exact
//! versions and archive pins, so another user can reproduce the setup.
//!
//! A pack is untrusted input. [`Pack::parse`] bounds its size and checks
//! every field before Modn resolves a package from it.

use super::manifest::valid_id;
use crate::acquisition::ArchiveDigest;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The pack lockfile schema that this Modn writes and reads.
pub const PACK_SCHEMA_VERSION: u32 = 1;

/// The largest pack lockfile that [`Pack::parse`] reads.
pub const MAX_PACK_BYTES: usize = 1024 * 1024;

const MAX_PACK_PACKAGES: usize = 4096;
const MAX_VERSION_BYTES: usize = 64;

/// A pack lockfile for one game.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct Pack {
    /// Always [`PACK_SCHEMA_VERSION`].
    pub schema_version: u32,
    /// The game ID of every package.
    pub game: String,
    /// The packages, each pinned to one release.
    pub packages: Vec<PackPackage>,
}

/// One catalog package of a pack.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct PackPackage {
    /// The bucket that publishes the mod.
    pub bucket: String,
    /// The mod ID in that bucket.
    #[serde(rename = "mod")]
    pub mod_id: String,
    /// The exact release version.
    pub version: String,
    /// The BLAKE3 digest of the release archive.
    pub blake3: String,
}

impl PackPackage {
    /// A pack entry for one release.
    #[must_use]
    pub fn new(bucket: String, mod_id: String, version: String, blake3: String) -> Self {
        Self {
            bucket,
            mod_id,
            version,
            blake3,
        }
    }
}

impl Pack {
    /// A pack of `packages` for `game`, sorted by bucket and mod ID.
    ///
    /// # Errors
    ///
    /// Returns the first field that [`Pack::parse`] would refuse.
    pub fn new(game: String, mut packages: Vec<PackPackage>) -> Result<Self> {
        packages.sort_by(|a, b| (&a.bucket, &a.mod_id).cmp(&(&b.bucket, &b.mod_id)));
        let pack = Self {
            schema_version: PACK_SCHEMA_VERSION,
            game,
            packages,
        };
        pack.validate()?;
        Ok(pack)
    }

    /// Read a pack lockfile from untrusted bytes.
    ///
    /// # Errors
    ///
    /// Refuses a file over [`MAX_PACK_BYTES`], malformed JSON, an unknown
    /// field or schema version, an invalid ID, version or digest, and a mod
    /// that the pack names twice.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > MAX_PACK_BYTES {
            bail!(
                "the pack lockfile is larger than {MAX_PACK_BYTES} bytes ({} bytes)",
                bytes.len()
            );
        }
        let pack: Self = serde_json::from_slice(bytes).context("malformed pack lockfile")?;
        pack.validate()?;
        Ok(pack)
    }

    /// The pack as pretty-printed JSON with a final newline.
    ///
    /// # Errors
    ///
    /// Returns a serialization error.
    pub fn to_json(&self) -> Result<String> {
        Ok(format!("{}\n", serde_json::to_string_pretty(self)?))
    }

    fn validate(&self) -> Result<()> {
        if self.schema_version != PACK_SCHEMA_VERSION {
            bail!(
                "unsupported pack schema_version {}; this Modn reads {PACK_SCHEMA_VERSION}",
                self.schema_version
            );
        }
        if !valid_id(&self.game) {
            bail!("the pack names an invalid game ID {:?}", self.game);
        }
        if self.packages.is_empty() {
            bail!("the pack lists no packages");
        }
        if self.packages.len() > MAX_PACK_PACKAGES {
            bail!("the pack lists more than {MAX_PACK_PACKAGES} packages");
        }
        let mut seen = BTreeSet::new();
        for package in &self.packages {
            if !valid_id(&package.bucket) {
                bail!("the pack names an invalid bucket {:?}", package.bucket);
            }
            if !valid_id(&package.mod_id) {
                bail!("the pack names an invalid mod ID {:?}", package.mod_id);
            }
            if package.version.is_empty()
                || package.version.len() > MAX_VERSION_BYTES
                || package.version.chars().any(char::is_control)
            {
                bail!(
                    "the pack names an invalid version {:?} for {}/{}",
                    package.version,
                    package.bucket,
                    package.mod_id
                );
            }
            ArchiveDigest::new(&package.blake3).with_context(|| {
                format!(
                    "the pack names an invalid BLAKE3 pin for {}/{}",
                    package.bucket, package.mod_id
                )
            })?;
            if !seen.insert(package.mod_id.as_str()) {
                bail!("the pack names mod {} twice", package.mod_id);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "pack_tests.rs"]
mod tests;
