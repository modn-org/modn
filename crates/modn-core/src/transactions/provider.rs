use crate::game_modules::valid_provider_community;
use crate::providers::{ProviderPackage, ProviderPackageVersion};
use crate::state::Store;
use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};

/// Online provider origin of one package that no bucket carries.
///
/// No bucket maintainer reviewed the package. A package has at most one
/// origin: a [`super::CatalogReference`], a [`super::NexusProvenance`] or this
/// record.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ProviderProvenance {
    /// Provider id, such as `thunderstore`.
    pub provider: String,
    /// Package name on the provider.
    pub package: String,
    /// Exact version on the provider.
    pub version: String,
}

impl ProviderProvenance {
    /// The origin of `version` of `package` on `provider`.
    ///
    /// # Errors
    ///
    /// Returns an error when `provider` is not a provider id.
    pub fn new(
        provider: &str,
        package: &ProviderPackage,
        version: &ProviderPackageVersion,
    ) -> Result<Self> {
        let provenance = Self {
            provider: provider.to_owned(),
            package: package.to_string(),
            version: version.to_string(),
        };
        provenance.validate()?;
        Ok(provenance)
    }

    pub(super) fn same_package(&self, other: &Self) -> bool {
        self.provider == other.provider && self.package == other.package
    }

    pub(super) fn validate(&self) -> Result<()> {
        if !valid_provider_community(&self.provider) {
            bail!("invalid provider provenance: provider {:?}", self.provider);
        }
        ProviderPackage::new(&self.package).context("invalid provider provenance")?;
        ProviderPackageVersion::new(&self.version).context("invalid provider provenance")?;
        Ok(())
    }
}

impl Store {
    /// The provider origin that managed package `package_id` recorded when it
    /// was installed, or `None` for a package with another origin.
    ///
    /// # Errors
    ///
    /// Returns an error when manager state cannot be read.
    pub fn provider_provenance(&self, package_id: &str) -> Result<Option<ProviderProvenance>> {
        of_connection(&self.connection, package_id)
    }
}

pub(crate) fn of_connection(
    connection: &Connection,
    package_id: &str,
) -> Result<Option<ProviderProvenance>> {
    let recorded: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master
         WHERE type='table' AND name='provider_provenance')",
        [],
        |row| row.get(0),
    )?;
    if !recorded {
        return Ok(None);
    }
    Ok(connection
        .query_row(
            "SELECT provider, package, version FROM provider_provenance WHERE package_id=?1",
            [package_id],
            |row| {
                Ok(ProviderProvenance {
                    provider: row.get(0)?,
                    package: row.get(1)?,
                    version: row.get(2)?,
                })
            },
        )
        .optional()?)
}

pub(super) fn record(
    tx: &Transaction<'_>,
    package_id: &str,
    provenance: &ProviderProvenance,
) -> Result<()> {
    provenance.validate()?;
    tx.execute(
        "INSERT INTO provider_provenance(package_id,provider,package,version)
         VALUES (?1,?2,?3,?4)",
        params![
            package_id,
            provenance.provider,
            provenance.package,
            provenance.version
        ],
    )?;
    Ok(())
}

pub(super) fn forget(tx: &Transaction<'_>, package_id: &str) -> Result<()> {
    tx.execute(
        "DELETE FROM provider_provenance WHERE package_id=?1",
        [package_id],
    )?;
    Ok(())
}
