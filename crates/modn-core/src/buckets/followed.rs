//! Move a registered catalog to the hosts that a signed key record names.
//!
//! A catalog that the user follows by signer key may change every host. The
//! record that names the new hosts carries the signature of the followed
//! key, so it has the trust of a signed `relocation.json`. The CLI checks the
//! record, adopts its hosts here, and then runs an ordinary sync with a
//! [`super::CatalogExpectation::FollowedKey`] expectation. When that sync
//! fails, the CLI restores the previous registration bytes.

use super::lock::{acquire_lock, LOCK_WAIT};
use super::manifest::valid_id;
use super::mirrors::{check_mirror_kinds, CatalogHost, MAX_CATALOG_MIRRORS};
use super::signature::CatalogPublicKey;
use super::store::{bounded_json, BucketStore};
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

/// The registration bytes before an adoption, for a restore.
#[must_use = "restore the registration when the next sync fails"]
pub struct PreviousRegistration(Vec<u8>);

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

    /// Store the followed state of catalog `name` atomically.
    ///
    /// # Errors
    ///
    /// Returns an error when the state cannot be written.
    pub fn save_followed_catalog(&self, name: &str, followed: &FollowedCatalog) -> Result<()> {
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

    /// Forget the followed key of catalog `name`.
    pub(in crate::buckets) fn forget_followed_catalog(&self, name: &str) -> Result<()> {
        match fs::remove_file(self.followed_path(name)?) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }

    /// Make `primary` the registered host of catalog `name` and `mirrors`
    /// its stored mirrors. The hosts must have the registered source kind.
    ///
    /// # Errors
    ///
    /// Returns an error when the bucket is not a registered catalog, a host
    /// is invalid or of another kind, or the registration cannot be written.
    pub fn adopt_catalog_hosts(
        &self,
        name: &str,
        primary: &CatalogHost,
        mirrors: &[CatalogHost],
    ) -> Result<PreviousRegistration> {
        Self::check_registry_root(&self.root)?;
        if !valid_id(name) || name == "main" {
            bail!("invalid or reserved catalog name");
        }
        if mirrors.len() > MAX_CATALOG_MIRRORS {
            bail!("a catalog lists at most {MAX_CATALOG_MIRRORS} mirrors");
        }
        let _lock = acquire_lock(
            &self.root.join(".git-sync.lock"),
            "unsafe catalog lock",
            "catalog sync already running",
            LOCK_WAIT,
        )?;
        let Some(previous) = self.stored_registration_bytes(name)? else {
            bail!("bucket is not registered: {name}");
        };
        let mut registration = self.registration(name)?;
        check_mirror_kinds(name, primary, mirrors)?;
        match (
            primary.zip_source(),
            primary.git_source(),
            &mut registration.zip,
            &mut registration.git,
        ) {
            (Some(source), None, Some(zip), None) => {
                source.validate()?;
                zip.source = source;
            }
            (None, Some(source), None, Some(git)) => {
                source.validate()?;
                git.source = source;
            }
            _ => bail!(
                "catalog {name} is registered with another source kind than {}",
                primary.kind_name()
            ),
        }
        registration.mirrors = (!mirrors.is_empty()).then(|| mirrors.to_vec());
        self.write_registration(name, &registration)?;
        Ok(PreviousRegistration(previous))
    }

    /// Put back the registration that [`Self::adopt_catalog_hosts`] replaced.
    ///
    /// # Errors
    ///
    /// Returns an error when the registration cannot be written.
    pub fn restore_catalog_registration(
        &self,
        name: &str,
        previous: PreviousRegistration,
    ) -> Result<()> {
        self.restore_registration(name, Some(&previous.0))
    }
}
