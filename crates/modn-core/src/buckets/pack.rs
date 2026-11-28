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
    /// The archives that the publisher uploaded beside the pack.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<PackFile>,
    /// The game module that the publisher uploaded beside the pack.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<PackModule>,
}

/// The release asset name of a pack module manifest.
pub const PACK_MODULE_MANIFEST: &str = "module.json";

/// A game module release that a published pack carries as two release
/// assets: [`PACK_MODULE_MANIFEST`] and [`PackModule::script_asset`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct PackModule {
    /// The module release version.
    pub version: String,
    /// The BLAKE3 digest of the manifest bytes followed by the entrypoint bytes.
    pub blake3: String,
    /// The Lua entrypoint filename that the manifest names.
    pub entrypoint: String,
}

impl PackModule {
    /// A module record.
    #[must_use]
    pub fn new(version: String, blake3: String, entrypoint: String) -> Self {
        Self {
            version,
            blake3,
            entrypoint,
        }
    }

    /// The release asset name of the module entrypoint.
    #[must_use]
    pub fn script_asset(&self) -> String {
        format!("module-{}", self.entrypoint)
    }
}

/// One archive that a published pack carries as a release asset.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct PackFile {
    /// The mod ID of the package whose archive this is.
    #[serde(rename = "mod")]
    pub mod_id: String,
    /// The release asset name.
    pub asset: String,
    /// Where the archive came from, as far as Modn knows.
    pub origin: PackOrigin,
}

/// The origin of an uploaded archive.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct PackOrigin {
    /// The catalog package: `bucket/game/mod`.
    pub package: String,
    /// The source URL of the bucket release, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// The authors that the bucket release names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub authors: Vec<String>,
}

impl PackFile {
    /// An uploaded archive record.
    #[must_use]
    pub fn new(mod_id: String, asset: String, origin: PackOrigin) -> Self {
        Self {
            mod_id,
            asset,
            origin,
        }
    }
}

impl PackOrigin {
    /// An origin record.
    #[must_use]
    pub fn new(package: String, url: Option<String>, authors: Vec<String>) -> Self {
        Self {
            package,
            url,
            authors,
        }
    }
}

/// Whether `name` is a safe release asset name: 1 to 128 ASCII letters,
/// digits, `.`, `_` or `-`, not starting with `.`.
#[must_use]
pub fn valid_asset_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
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
            files: Vec::new(),
            module: None,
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

    /// The pack with `files` as its uploaded archives.
    ///
    /// # Errors
    ///
    /// Returns the first file record that [`Pack::parse`] would refuse.
    pub fn with_files(mut self, files: Vec<PackFile>) -> Result<Self> {
        self.files = files;
        self.validate()?;
        Ok(self)
    }

    /// The pack with `module` as its uploaded game module.
    ///
    /// # Errors
    ///
    /// Returns the first module field that [`Pack::parse`] would refuse.
    pub fn with_module(mut self, module: PackModule) -> Result<Self> {
        self.module = Some(module);
        self.validate()?;
        Ok(self)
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
            check_version(&package.version).with_context(|| {
                format!(
                    "the pack names an invalid version for {}/{}",
                    package.bucket, package.mod_id
                )
            })?;
            if !valid_id(&package.bucket) {
                bail!("the pack names an invalid bucket {:?}", package.bucket);
            }
            if !valid_id(&package.mod_id) {
                bail!("the pack names an invalid mod ID {:?}", package.mod_id);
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
        let mut assets = BTreeSet::new();
        let script_asset = self.module.as_ref().map(PackModule::script_asset);
        if let Some(module) = &self.module {
            check_version(&module.version).context("the pack module has an invalid version")?;
            ArchiveDigest::new(&module.blake3)
                .context("the pack module has an invalid BLAKE3 pin")?;
            let script = script_asset.as_deref().unwrap_or_default();
            if !module.entrypoint.ends_with(".lua") || !valid_asset_name(script) {
                bail!(
                    "the pack module names an invalid entrypoint {:?}",
                    module.entrypoint
                );
            }
            assets.insert(PACK_MODULE_MANIFEST);
            assets.insert(script);
        }
        for file in &self.files {
            if !seen.contains(file.mod_id.as_str()) {
                bail!(
                    "the pack uploads an archive for {}, which it does not list",
                    file.mod_id
                );
            }
            if !valid_asset_name(&file.asset) || !assets.insert(file.asset.as_str()) {
                bail!(
                    "the pack names an invalid or repeated asset {:?}",
                    file.asset
                );
            }
        }
        Ok(())
    }
}

fn check_version(version: &str) -> Result<()> {
    if version.is_empty()
        || version.len() > MAX_VERSION_BYTES
        || version.chars().any(char::is_control)
    {
        bail!("invalid version {version:?}");
    }
    Ok(())
}

#[cfg(test)]
#[path = "pack_tests.rs"]
mod tests;
