//! Registration file reads and the atomic registration write.
use super::BucketStore;
use crate::buckets::git::StoredGitCatalogRevision;
use crate::buckets::manifest::valid_id;
use crate::buckets::revision::CatalogKind;
use crate::buckets::sequence::StoredSequence;
use crate::buckets::zip_source::StoredZipCatalogRevision;
use crate::buckets::{CatalogHost, CatalogRevision, ModuleSourceTrust};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Profile file that records the accepted sequence of the official `main` bucket.
const MAIN_SEQUENCE_FILE: &str = "main.json";

impl BucketStore {
    /// Atomically replace one bucket registration file.
    pub(in crate::buckets) fn write_registration(
        &self,
        name: &str,
        registration: &Registration,
    ) -> Result<()> {
        Self::check_registry_root(&self.root)?;
        #[cfg(test)]
        if self
            .fail_next_registration_write
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            bail!("injected registration write failure");
        }
        registration.validate()?;
        let bytes = serde_json::to_vec(registration)?;
        if bytes.len() as u64 > MAX_JSON {
            bail!("bucket registration exceeds size limit");
        }
        self.write_registration_bytes(name, &bytes)
    }

    /// Atomically write exact registration bytes, bypassing the test seam.
    fn write_registration_bytes(&self, name: &str, bytes: &[u8]) -> Result<()> {
        let dir = self.root.join("registrations");
        if let Ok(meta) = fs::symlink_metadata(&dir) {
            if !meta.is_dir() || meta.file_type().is_symlink() {
                bail!("unsafe bucket registry");
            }
        }
        fs::create_dir_all(&dir)?;
        let mut temp = tempfile::NamedTempFile::new_in(&self.root)?;
        temp.as_file_mut().write_all(bytes)?;
        temp.as_file().sync_all()?;
        temp.persist(dir.join(format!("{name}.json")))?;
        Ok(())
    }

    /// The accepted signed sequence of one registered bucket, when it has one.
    pub(in crate::buckets) fn stored_sequence(&self, name: &str) -> Result<Option<StoredSequence>> {
        let path = self.root.join("registrations").join(format!("{name}.json"));
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
            Ok(_) => Ok(bounded_json::<Registration>(&path)?.accepted().cloned()),
        }
    }

    /// The accepted signed sequence of the official `main` bucket.
    pub(in crate::buckets) fn main_sequence(&self) -> Result<Option<StoredSequence>> {
        let path = self.root.join(MAIN_SEQUENCE_FILE);
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
            Ok(_) => {}
        }
        let record: MainSequenceRecord = bounded_json(&path)?;
        if record.schema_version != 1 {
            bail!(
                "{MAIN_SEQUENCE_FILE} uses schema_version {}; Modn supports 1",
                record.schema_version
            );
        }
        Ok(record.accepted)
    }

    /// Atomically record the accepted signed sequence of the official `main` bucket.
    pub(in crate::buckets) fn write_main_sequence(&self, accepted: &StoredSequence) -> Result<()> {
        Self::check_registry_root(&self.root)?;
        fs::create_dir_all(&self.root)?;
        let bytes = serde_json::to_vec(&MainSequenceRecord {
            schema_version: 1,
            accepted: Some(accepted.clone()),
        })?;
        if bytes.len() as u64 > MAX_JSON {
            bail!("main sequence record exceeds size limit");
        }
        self.write_bytes(&self.root.join(MAIN_SEQUENCE_FILE), &bytes)
    }

    fn write_bytes(&self, target: &Path, bytes: &[u8]) -> Result<()> {
        let mut temp = tempfile::NamedTempFile::new_in(&self.root)?;
        temp.as_file_mut().write_all(bytes)?;
        temp.as_file().sync_all()?;
        temp.persist(target)?;
        Ok(())
    }

    pub(in crate::buckets) fn publish_catalog(
        &self,
        name: &str,
        path: PathBuf,
        revision: CatalogRevision,
        mirrors: Vec<CatalogHost>,
        trusted: bool,
        accepted: Option<StoredSequence>,
    ) -> Result<()> {
        let module_trust = trusted.then(|| ModuleSourceTrust {
            signer_key_id: revision.signer().key_id.clone(),
        });
        let registration = Registration::catalog(path, revision, module_trust, mirrors, accepted);
        self.write_registration(name, &registration)
    }

    /// Read one registration without creating registry directories.
    pub(in crate::buckets) fn registration(&self, name: &str) -> Result<Registration> {
        if !valid_id(name) || name == "main" {
            bail!("invalid or reserved bucket name");
        }
        if !self.registrations()?.contains_key(name) {
            bail!("bucket is not registered: {name}");
        }
        bounded_json(&self.root.join("registrations").join(format!("{name}.json")))
    }

    /// Registered bucket names and their on-disk root paths, without loading
    /// package manifests.
    ///
    /// # Errors
    /// Returns an error when the registration directory or a registration file
    /// is unsafe or unreadable.
    pub fn registered_roots(&self) -> Result<Vec<(String, PathBuf)>> {
        Ok(self
            .registrations()?
            .into_iter()
            .map(|(name, registration)| (name, registration.path))
            .collect())
    }
}

const MAX_JSON: u64 = 32 * 1024;

/// One bucket registration file.
///
/// The on-disk form is the [`RawRegistration`] field list, which keeps the
/// original JSON schema. A value is built only through [`Registration::local`],
/// [`Registration::catalog`] or deserialization, and every path validates the
/// same invariants: a registration names at most one catalog kind, and a local
/// folder bucket carries no catalog-only metadata.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(try_from = "RawRegistration", into = "RawRegistration")]
pub(in crate::buckets) struct Registration {
    pub(in crate::buckets) path: PathBuf,
    git: Option<StoredGitCatalogRevision>,
    zip: Option<StoredZipCatalogRevision>,
    module_trust: Option<ModuleSourceTrust>,
    /// Mirrors listed by the latest verified revision.
    mirrors: Option<Vec<CatalogHost>>,
    /// Highest signed sequence number accepted for this bucket.
    accepted: Option<StoredSequence>,
}

/// The stored JSON shape of one registration. Keeping it separate from
/// [`Registration`] lets deserialization reject invalid field combinations.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct RawRegistration {
    path: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    git: Option<StoredGitCatalogRevision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    zip: Option<StoredZipCatalogRevision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    module_trust: Option<ModuleSourceTrust>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mirrors: Option<Vec<CatalogHost>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    accepted: Option<StoredSequence>,
}

impl TryFrom<RawRegistration> for Registration {
    type Error = anyhow::Error;

    fn try_from(raw: RawRegistration) -> Result<Self> {
        let registration = Self {
            path: raw.path,
            git: raw.git,
            zip: raw.zip,
            module_trust: raw.module_trust,
            mirrors: raw.mirrors,
            accepted: raw.accepted,
        };
        registration.validate()?;
        Ok(registration)
    }
}

impl From<Registration> for RawRegistration {
    fn from(registration: Registration) -> Self {
        Self {
            path: registration.path,
            git: registration.git,
            zip: registration.zip,
            module_trust: registration.module_trust,
            mirrors: registration.mirrors,
            accepted: registration.accepted,
        }
    }
}

/// Profile record beside `buckets/main/` for the official bucket.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct MainSequenceRecord {
    schema_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    accepted: Option<StoredSequence>,
}

impl Registration {
    /// A local folder bucket, which names no catalog and carries no catalog
    /// metadata.
    pub(in crate::buckets) fn local(path: PathBuf) -> Self {
        Self {
            path,
            git: None,
            zip: None,
            module_trust: None,
            mirrors: None,
            accepted: None,
        }
    }

    /// A catalog registration naming exactly one of a Git or ZIP source.
    pub(in crate::buckets) fn catalog(
        path: PathBuf,
        revision: CatalogRevision,
        module_trust: Option<ModuleSourceTrust>,
        mirrors: Vec<CatalogHost>,
        accepted: Option<StoredSequence>,
    ) -> Self {
        let (git, zip) = match revision {
            CatalogRevision::Git(revision) => (Some(revision.into()), None),
            CatalogRevision::Zip(revision) => (None, Some(revision.into())),
        };
        Self {
            path,
            git,
            zip,
            module_trust,
            mirrors: Some(mirrors),
            accepted,
        }
    }

    /// Record the module-trust acknowledgement of this catalog registration.
    pub(in crate::buckets) fn with_module_trust(
        mut self,
        trust: ModuleSourceTrust,
    ) -> Result<Self> {
        self.module_trust = Some(trust);
        self.validate()?;
        Ok(self)
    }

    /// Remove the module-trust record of this catalog registration.
    pub(in crate::buckets) fn without_module_trust(mut self) -> Self {
        self.module_trust = None;
        self
    }

    /// True when this registration names a catalog tree that a sync created.
    pub(in crate::buckets) fn is_catalog(&self) -> bool {
        self.kind().is_some()
    }

    pub(in crate::buckets) fn kind(&self) -> Option<CatalogKind> {
        match (&self.git, &self.zip) {
            (Some(_), _) => Some(CatalogKind::Git),
            (None, Some(_)) => Some(CatalogKind::Zip),
            (None, None) => None,
        }
    }

    pub(in crate::buckets) fn git(&self) -> Option<&StoredGitCatalogRevision> {
        self.git.as_ref()
    }

    pub(in crate::buckets) fn zip(&self) -> Option<&StoredZipCatalogRevision> {
        self.zip.as_ref()
    }

    pub(in crate::buckets) fn module_trust(&self) -> Option<&ModuleSourceTrust> {
        self.module_trust.as_ref()
    }

    pub(in crate::buckets) fn mirrors(&self) -> &[CatalogHost] {
        self.mirrors.as_deref().unwrap_or_default()
    }

    pub(in crate::buckets) fn accepted(&self) -> Option<&StoredSequence> {
        self.accepted.as_ref()
    }

    pub(in crate::buckets) fn revision(&self, name: &str) -> Result<Option<CatalogRevision>> {
        if let Some(zip) = &self.zip {
            return Ok(Some(CatalogRevision::Zip(zip.clone().revision())));
        }
        self.git
            .clone()
            .map(|stored| stored.revision(name).map(CatalogRevision::Git))
            .transpose()
    }

    pub(in crate::buckets) fn catalog_signer(&self) -> Option<&crate::buckets::CatalogSigner> {
        self.zip
            .as_ref()
            .map(|zip| &zip.signer)
            .or_else(|| self.git.as_ref().and_then(|git| git.signer.as_ref()))
    }

    /// Reject a registration that names two catalog kinds at once, or that
    /// gives a local folder bucket catalog-only metadata.
    fn validate(&self) -> Result<()> {
        match (&self.git, &self.zip) {
            (Some(_), Some(_)) => {
                bail!("bucket registration cannot name both a Git and a ZIP catalog")
            }
            (None, None) => {
                if self.module_trust.is_some() {
                    bail!("local folder bucket registration cannot record module trust");
                }
                if self.mirrors.is_some() {
                    bail!("local folder bucket registration cannot list catalog mirrors");
                }
                if self.accepted.is_some() {
                    bail!("local folder bucket registration cannot accept a catalog sequence");
                }
            }
            _ => {}
        }
        Ok(())
    }
}

pub(in crate::buckets) fn bounded_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    if !fs::symlink_metadata(path)?.file_type().is_file() {
        bail!("bucket metadata must be a regular file: {}", path.display());
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_JSON + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_JSON {
        bail!("bucket metadata exceeds size limit");
    }
    serde_json::from_slice(&bytes)
        .with_context(|| format!("invalid bucket JSON {}", path.display()))
}

#[cfg(test)]
mod tests;
