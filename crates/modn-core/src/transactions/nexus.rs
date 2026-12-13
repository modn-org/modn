use crate::acquisition::NexusFile;
use crate::state::Store;
use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};

/// Nexus Mods origin of one package installed directly from an `nxm://` link.
///
/// The record carries no credential or download URL: the API key, the nxm
/// grant values and CDN URLs that produced the archive are never persisted.
/// It records one uncataloged package only; a catalog release carries
/// [`super::CatalogReference`] instead, and the two never coexist.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct NexusProvenance {
    /// Nexus game domain, such as `cyberpunk2077`.
    pub game_domain: String,
    /// Numeric Nexus mod ID.
    pub mod_id: u64,
    /// Numeric Nexus file ID.
    pub file_id: u64,
    /// Archive file name on Nexus Mods.
    pub file_name: String,
    /// Mod name as Nexus Mods publishes it, when the caller knows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_name: Option<String>,
    /// File version as Nexus Mods publishes it, when the caller knows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_version: Option<String>,
}

impl NexusProvenance {
    /// Validate one Nexus origin and build its provenance record.
    pub fn new(
        game_domain: &str,
        mod_id: u64,
        file_id: u64,
        file_name: &str,
        upstream_name: Option<String>,
        upstream_version: Option<String>,
    ) -> Result<Self> {
        NexusFile::new(game_domain, mod_id, file_id, file_name)?;
        validate_optional(upstream_name.as_deref(), "upstream name")?;
        validate_optional(upstream_version.as_deref(), "upstream version")?;
        Ok(Self {
            game_domain: game_domain.to_owned(),
            mod_id,
            file_id,
            file_name: file_name.to_owned(),
            upstream_name,
            upstream_version,
        })
    }

    /// Build the provenance record of an already-validated Nexus file.
    pub fn from_file(
        file: &NexusFile,
        upstream_name: Option<String>,
        upstream_version: Option<String>,
    ) -> Result<Self> {
        Self::new(
            file.game_domain().as_str(),
            file.mod_id(),
            file.file_id(),
            file.file_name(),
            upstream_name,
            upstream_version,
        )
    }

    /// Re-validate a record whose public fields may have been changed.
    pub fn validate(&self) -> Result<()> {
        NexusFile::new(
            &self.game_domain,
            self.mod_id,
            self.file_id,
            &self.file_name,
        )
        .context("invalid Nexus provenance")?;
        validate_optional(self.upstream_name.as_deref(), "upstream name")?;
        validate_optional(self.upstream_version.as_deref(), "upstream version")?;
        Ok(())
    }
}

fn validate_optional(value: Option<&str>, label: &str) -> Result<()> {
    if let Some(value) = value {
        if value.is_empty() || value.chars().count() > 1024 || value.chars().any(char::is_control) {
            bail!("invalid Nexus {label}");
        }
    }
    Ok(())
}

impl Store {
    /// The Nexus origin that managed package `package_id` recorded when it
    /// was installed, or `None` for a plain or catalog package.
    pub fn nexus_provenance(&self, package_id: &str) -> Result<Option<NexusProvenance>> {
        of_connection(&self.connection, package_id)
    }
}

pub(crate) fn of_connection(
    connection: &Connection,
    package_id: &str,
) -> Result<Option<NexusProvenance>> {
    let recorded: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master
         WHERE type='table' AND name='nexus_provenance')",
        [],
        |row| row.get(0),
    )?;
    if !recorded {
        return Ok(None);
    }
    let row = connection
        .query_row(
            "SELECT game_domain, mod_id, file_id, file_name, upstream_name, upstream_version
             FROM nexus_provenance WHERE package_id=?1",
            [package_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, Option<String>>(5)?,
                ))
            },
        )
        .optional()?;
    row.map(
        |(game_domain, mod_id, file_id, file_name, upstream_name, upstream_version)| {
            let unsigned = |value: i64, label: &str| {
                u64::try_from(value).with_context(|| format!("invalid Nexus provenance {label}"))
            };
            Ok(NexusProvenance {
                game_domain,
                mod_id: unsigned(mod_id, "mod ID")?,
                file_id: unsigned(file_id, "file ID")?,
                file_name,
                upstream_name,
                upstream_version,
            })
        },
    )
    .transpose()
}

pub(super) fn record(
    tx: &Transaction<'_>,
    package_id: &str,
    provenance: &NexusProvenance,
) -> Result<()> {
    provenance.validate()?;
    let mod_id = i64::try_from(provenance.mod_id).context("Nexus mod ID does not fit state")?;
    let file_id = i64::try_from(provenance.file_id).context("Nexus file ID does not fit state")?;
    tx.execute(
        "INSERT INTO nexus_provenance
             (package_id,game_domain,mod_id,file_id,file_name,upstream_name,upstream_version)
         VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![
            package_id,
            provenance.game_domain,
            mod_id,
            file_id,
            provenance.file_name,
            provenance.upstream_name,
            provenance.upstream_version
        ],
    )?;
    Ok(())
}

pub(super) fn forget(tx: &Transaction<'_>, package_id: &str) -> Result<()> {
    tx.execute(
        "DELETE FROM nexus_provenance WHERE package_id=?1",
        [package_id],
    )?;
    Ok(())
}
