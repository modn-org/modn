//! Trust decisions about published packs.
//!
//! `pack-trust.json` in the manager profile records two things:
//!
//! - The signer key of each GitHub repository that the user imported a
//!   pack from. The first import records the key; a later import from the
//!   same repository must carry the same key (trust on first use).
//! - Each repository for which the user confirmed the right to redistribute
//!   the archives that a pack publish uploads.

use super::signature::CatalogPublicKey;
use super::store::bounded_json;
use crate::manager_roots::ManagerRoots;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::path::PathBuf;

/// The file name of the pack trust store in the manager profile.
pub const PACK_TRUST_FILE: &str = "pack-trust.json";
const SCHEMA_VERSION: u32 = 1;

/// The result of checking a pack signer against the trust store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SignerCheck {
    /// Modn had no signer for the repository and recorded this one.
    Recorded,
    /// The signer matches the one that Modn recorded earlier.
    Known,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct TrustFile {
    schema_version: u32,
    #[serde(default)]
    signers: BTreeMap<String, String>,
    #[serde(default)]
    redistribution_confirmed: BTreeSet<String>,
}

/// The pack trust store of one manager profile.
#[derive(Clone, Debug)]
pub struct PackTrust {
    path: PathBuf,
}

impl PackTrust {
    /// The pack trust store of `roots`.
    #[must_use]
    pub fn new(roots: &ManagerRoots) -> Self {
        Self {
            path: roots.profile().join(PACK_TRUST_FILE),
        }
    }

    fn read(&self) -> Result<TrustFile> {
        match fs::symlink_metadata(&self.path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(TrustFile {
                    schema_version: SCHEMA_VERSION,
                    signers: BTreeMap::new(),
                    redistribution_confirmed: BTreeSet::new(),
                })
            }
            Err(error) => return Err(error.into()),
            Ok(_) => {}
        }
        let file: TrustFile = bounded_json(&self.path).context("pack trust store")?;
        if file.schema_version != SCHEMA_VERSION {
            bail!(
                "the pack trust store uses schema_version {}; Modn reads version {SCHEMA_VERSION}",
                file.schema_version
            );
        }
        Ok(file)
    }

    fn write(&self, file: &TrustFile) -> Result<()> {
        let directory = self
            .path
            .parent()
            .context("the pack trust store needs a profile folder")?;
        fs::create_dir_all(directory)?;
        let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
        temporary.write_all(&serde_json::to_vec_pretty(file)?)?;
        temporary.as_file().sync_all()?;
        temporary
            .persist(&self.path)
            .map_err(|error| error.error)
            .context("write the pack trust store")?;
        Ok(())
    }

    /// Check the signer `key_text` of `repository` and record it on first
    /// use.
    ///
    /// # Errors
    ///
    /// Refuses a malformed key and a key that differs from the recorded one,
    /// and returns an error when the store cannot be read or written.
    pub fn check_signer(&self, repository: &str, key_text: &str) -> Result<SignerCheck> {
        let key = CatalogPublicKey::parse(key_text)?;
        let mut file = self.read()?;
        if let Some(recorded) = file.signers.get(repository) {
            let recorded = CatalogPublicKey::parse(recorded)
                .context("the pack trust store holds a malformed signer key")?;
            if recorded.key_id() != key.key_id() {
                bail!(
                    "the pack signer of {repository} changed from key {} to {}; Modn trusts \
                     only the first signer of a repository",
                    recorded.key_id(),
                    key.key_id()
                );
            }
            return Ok(SignerCheck::Known);
        }
        file.signers
            .insert(repository.to_owned(), key_text.trim().to_owned());
        self.write(&file)?;
        Ok(SignerCheck::Recorded)
    }

    /// Whether the user confirmed the right to redistribute uploads to
    /// `repository`.
    ///
    /// # Errors
    ///
    /// Returns an error when the store cannot be read or is malformed.
    pub fn redistribution_confirmed(&self, repository: &str) -> Result<bool> {
        Ok(self.read()?.redistribution_confirmed.contains(repository))
    }

    /// Remember that the user confirmed the right to redistribute uploads to
    /// `repository`.
    ///
    /// # Errors
    ///
    /// Returns an error when the store cannot be read or written.
    pub fn confirm_redistribution(&self, repository: &str) -> Result<()> {
        let mut file = self.read()?;
        if file.redistribution_confirmed.insert(repository.to_owned()) {
            self.write(&file)?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "pack_trust_tests.rs"]
mod tests;
