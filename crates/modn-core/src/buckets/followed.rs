//! The followed signer key of a catalog, and the sync that a key record names.
//!
//! A catalog that the user follows by signer key may change every host. The
//! record that names the new hosts carries the signature of the followed
//! key, so it has the trust of a signed `relocation.json`. The CLI verifies
//! the record and then syncs from its hosts with a
//! [`super::CatalogExpectation::FollowedKey`] expectation. The registration
//! moves only after that sync verifies, so a failed or interrupted sync keeps
//! the previous registration and catalog.

use super::expectation::CatalogExpectation;
use super::lock::{acquire_lock, LOCK_WAIT};
use super::manifest::valid_id;
use super::signature::CatalogPublicKey;
use super::store::{bounded_json, BucketStore};
use crate::error::{coded, ErrorCode};
use anyhow::{bail, Context, Result};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::PathBuf;

const FOLLOWED_SCHEMA_VERSION: u32 = 1;

/// Where the registered hosts of a followed catalog came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum OriginSource {
    /// The hosts that the user registered, or that a signed catalog moved to.
    Registration,
    /// The hosts that the signed DHT record of the followed key named.
    Dht,
}

/// A catalog that the user follows by its signer key.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct FollowedCatalog {
    /// The followed minisign key.
    pub key: CatalogPublicKey,
    /// Whether each sync stores the signed record on the DHT again.
    pub republish: bool,
    /// Where the registered hosts came from.
    pub origin_source: OriginSource,
    /// The latest verified signed record of the key, when Modn has one.
    pub record: Option<Vec<u8>>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FollowedFile {
    schema_version: u32,
    key: String,
    republish: bool,
    origin_source: OriginSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    record: Option<String>,
}

impl FollowedCatalog {
    /// A followed catalog with republishing off, whose hosts came from the
    /// registration, and without a stored record.
    #[must_use]
    pub fn new(key: CatalogPublicKey) -> Self {
        Self {
            key,
            republish: false,
            origin_source: OriginSource::Registration,
            record: None,
        }
    }
}

impl BucketStore {
    fn followed_path(&self, name: &str) -> Result<PathBuf> {
        if !valid_id(name) || name == "main" {
            bail!("invalid or reserved catalog name");
        }
        Ok(self.root.join("followed").join(format!("{name}.json")))
    }

    /// The followed key of catalog `name`, if the user follows one.
    ///
    /// # Errors
    ///
    /// Returns an error when the followed state cannot be read or is invalid.
    pub fn followed_catalog(&self, name: &str) -> Result<Option<FollowedCatalog>> {
        let path = self.followed_path(name)?;
        if !path.is_file() {
            return Ok(None);
        }
        let file: FollowedFile = bounded_json(&path)?;
        if file.schema_version != FOLLOWED_SCHEMA_VERSION {
            bail!("unsupported followed catalog state for {name}");
        }
        let record = file
            .record
            .map(|text| STANDARD.decode(text))
            .transpose()
            .with_context(|| format!("the stored record of {name} is not base64"))?;
        Ok(Some(FollowedCatalog {
            key: CatalogPublicKey::parse(&file.key)?,
            republish: file.republish,
            origin_source: file.origin_source,
            record,
        }))
    }

    pub(super) fn has_followed_file(&self, name: &str) -> Result<bool> {
        match fs::symlink_metadata(self.followed_path(name)?) {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    /// Store the followed state of catalog `name` atomically under the sync lock.
    ///
    /// # Errors
    ///
    /// Returns an error when the state cannot be written or the lock cannot be acquired.
    pub fn save_followed_catalog(&self, name: &str, followed: &FollowedCatalog) -> Result<()> {
        Self::check_registry_root(&self.root)?;
        if !valid_id(name) || name == "main" {
            bail!("invalid or reserved catalog name");
        }
        fs::create_dir_all(&self.root)?;
        let _lock = acquire_lock(
            &self.root.join(".git-sync.lock"),
            "unsafe catalog lock",
            "catalog sync already running",
            LOCK_WAIT,
        )?;
        self.save_followed_catalog_locked(name, followed)
    }

    pub(super) fn save_followed_catalog_locked(
        &self,
        name: &str,
        followed: &FollowedCatalog,
    ) -> Result<()> {
        Self::check_registry_root(&self.root)?;
        let path = self.followed_path(name)?;
        let file = FollowedFile {
            schema_version: FOLLOWED_SCHEMA_VERSION,
            key: followed.key.to_line(),
            republish: followed.republish,
            origin_source: followed.origin_source,
            record: followed.record.as_ref().map(|bytes| STANDARD.encode(bytes)),
        };
        let directory = self.root.join("followed");
        fs::create_dir_all(&directory)?;
        let mut temp = tempfile::NamedTempFile::new_in(&directory)?;
        temp.as_file_mut().write_all(&serde_json::to_vec(&file)?)?;
        temp.as_file().sync_all()?;
        temp.persist(path)?;
        Ok(())
    }

    pub(super) fn restore_followed_catalog_locked(
        &self,
        name: &str,
        previous: Option<&FollowedCatalog>,
    ) -> Result<()> {
        match previous {
            Some(previous) => self.save_followed_catalog_locked(name, previous),
            None => self.forget_followed_catalog_locked(name),
        }
    }

    /// Forget the followed key of catalog `name` under the sync lock.
    ///
    /// `bucket remove` clears the key atomically after it removes the
    /// registration.
    ///
    /// # Errors
    ///
    /// Returns an error when the stored key file exists and cannot be removed.
    pub fn forget_followed_catalog(&self, name: &str) -> Result<()> {
        if !valid_id(name) || name == "main" {
            bail!("invalid or reserved catalog name");
        }
        if !self.root.exists() {
            return Ok(());
        }
        Self::check_registry_root(&self.root)?;
        let _lock = acquire_lock(
            &self.root.join(".git-sync.lock"),
            "unsafe catalog lock",
            "catalog sync already running",
            LOCK_WAIT,
        )?;
        self.forget_followed_catalog_locked(name)
    }

    pub(super) fn forget_followed_catalog_locked(&self, name: &str) -> Result<()> {
        match fs::remove_file(self.followed_path(name)?) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }
}

pub(super) fn enforce_followed_expectation(
    name: &str,
    registered: bool,
    expected: Option<&CatalogExpectation>,
    stored: Option<&FollowedCatalog>,
    follow_update: Option<&FollowedCatalog>,
) -> Result<Option<CatalogExpectation>> {
    if let Some(followed) = follow_update {
        if !matches!(
            expected,
            Some(CatalogExpectation::FollowedKey { key, .. }) if *key == followed.key
        ) {
            return Err(coded(
                ErrorCode::BucketFingerprintMismatch,
                format!(
                    "followed key {} does not match the sync expectation for catalog {name}",
                    followed.key.key_id()
                ),
            ));
        }
        if registered {
            if let Some(stored) = stored.filter(|stored| stored.key != followed.key) {
                return Err(coded(
                    ErrorCode::BucketFingerprintMismatch,
                    format!(
                        "catalog {name} already follows key {}; remove it before following a different key",
                        stored.key.key_id()
                    ),
                ));
            }
        }
    }
    let Some(stored) = stored else {
        return Ok(None);
    };
    if !registered && follow_update.is_some() {
        return Ok(None);
    }
    match expected {
        None => Ok(Some(CatalogExpectation::FollowedKey {
            key: stored.key.clone(),
            digest: None,
        })),
        Some(CatalogExpectation::FollowedKey { key, .. }) if *key != stored.key => Err(coded(
            ErrorCode::BucketFingerprintMismatch,
            format!(
                "catalog {name} already follows key {}; remove it before following a different key",
                stored.key.key_id()
            ),
        )),
        Some(CatalogExpectation::KnownFingerprint(expected_id))
            if *expected_id != stored.key.key_id() =>
        {
            Err(coded(
                ErrorCode::BucketFingerprintMismatch,
                format!(
                    "catalog {name} follows key {}, which does not match expected fingerprint {expected_id}",
                    stored.key.key_id()
                ),
            ))
        }
        Some(CatalogExpectation::FollowedKey { .. } | CatalogExpectation::KnownFingerprint(_)) => {
            Ok(None)
        }
    }
}
