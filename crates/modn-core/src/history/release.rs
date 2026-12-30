use super::{HistoryContext, ReleaseMetadata};
use crate::acquisition::{source_cache_url, ArchiveCache, ArchiveDigest, CacheKey};
use crate::state::Store;
use crate::transactions::{CatalogRelease, DirectOrigin, ProviderInstall, ReleaseDeclarations};
use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use std::path::{Path, PathBuf};

pub(crate) fn metadata_for(
    context: &HistoryContext,
    package_id: &str,
    release: Option<&CatalogRelease>,
    archive_blake3: Option<&str>,
    origin: Option<DirectOrigin<'_>>,
) -> ReleaseMetadata {
    let provided = origin.and_then(DirectOrigin::provider);
    let standalone = if release.is_none() && provided.is_none() {
        context.standalone.as_ref()
    } else {
        None
    };
    ReleaseMetadata {
        mod_id: release
            .map(|release| release.reference.mod_id.clone())
            .or_else(|| provided.map(|install| install.origin.package.clone()))
            .or_else(|| standalone.map(|package| package.mod_id.clone()))
            .unwrap_or_else(|| package_id.to_owned()),
        version: release
            .and_then(|release| release.version.clone())
            .or_else(|| provided.map(|install| install.origin.version.clone()))
            .or_else(|| standalone.and_then(|package| package.version.clone())),
        source: release
            .and_then(|release| context.sources.get(&release.reference.to_string()).cloned())
            .or_else(|| provided.map(ProviderInstall::source))
            .or_else(|| standalone.map(|package| package.source.clone())),
        archive_blake3: archive_blake3.map(str::to_owned),
        catalog: release.map(|release| release.reference.clone()),
        declarations: Some(
            release
                .map(ReleaseDeclarations::of)
                .or_else(|| provided.map(ProviderInstall::declarations))
                .unwrap_or_default(),
        ),
        nexus: origin.and_then(DirectOrigin::nexus).cloned(),
        provider: provided.map(|install| install.origin.clone()),
    }
}

pub(crate) fn record_metadata(
    tx: &Transaction<'_>,
    package_id: &str,
    metadata: &ReleaseMetadata,
) -> Result<()> {
    let source = metadata
        .source
        .as_ref()
        .map(serde_json::to_string)
        .transpose()?;
    let catalog = metadata
        .catalog
        .as_ref()
        .map(serde_json::to_string)
        .transpose()?;
    let declarations = metadata
        .declarations
        .as_ref()
        .map(serde_json::to_string)
        .transpose()?;
    tx.execute(
        "INSERT OR REPLACE INTO managed_package_releases
             (package_id, mod_id, version, source, archive_blake3, catalog, declarations)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            package_id,
            metadata.mod_id,
            metadata.version,
            source,
            metadata.archive_blake3,
            catalog,
            declarations
        ],
    )?;
    Ok(())
}

pub(crate) fn package_metadata(
    connection: &Connection,
    package_id: &str,
) -> Result<Option<ReleaseMetadata>> {
    if !has_table(connection, "managed_package_releases")? {
        return Ok(None);
    }
    let recorded = has_column(connection, "managed_package_releases", "catalog")?
        && has_column(connection, "managed_package_releases", "declarations")?;
    let (catalog, declarations) = if recorded {
        ("catalog", "declarations")
    } else {
        ("NULL", "NULL")
    };
    let mut statement = connection.prepare(&format!(
        "SELECT mod_id, version, source, archive_blake3, {catalog}, {declarations}
         FROM managed_package_releases WHERE package_id=?1"
    ))?;
    let row = statement
        .query_row([package_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, Option<String>>(5)?,
            ))
        })
        .optional()?;
    let nexus = crate::transactions::nexus::of_connection(connection, package_id)?;
    let provider = crate::transactions::provider::of_connection(connection, package_id)?;
    row.map(
        |(mod_id, version, source, archive_blake3, catalog, declarations)| {
            Ok(ReleaseMetadata {
                nexus: nexus.clone(),
                provider: provider.clone(),
                mod_id,
                version,
                source: source
                    .map(|text| serde_json::from_str(&text))
                    .transpose()
                    .context("invalid recorded source descriptor")?,
                archive_blake3,
                catalog: catalog
                    .map(|text| serde_json::from_str(&text))
                    .transpose()
                    .context("invalid recorded catalog reference")?,
                declarations: declarations
                    .map(|text| serde_json::from_str(&text))
                    .transpose()
                    .context("invalid recorded release declarations")?,
            })
        },
    )
    .transpose()
}

pub(crate) fn ensure_schema(connection: &Connection) -> Result<()> {
    for name in ["catalog", "declarations"] {
        if !has_column(connection, "managed_package_releases", name)? {
            connection.execute_batch(&format!(
                "ALTER TABLE managed_package_releases ADD COLUMN {name} TEXT;"
            ))?;
        }
    }
    Ok(())
}

fn has_table(connection: &Connection, name: &str) -> Result<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
        [name],
        |row| row.get(0),
    )?)
}

pub(crate) fn archive_cache_for_state_root(state_root: &Path) -> ArchiveCache {
    if let Some(root) = std::env::var_os("MODN_CACHE").filter(|value| !value.is_empty()) {
        return ArchiveCache::new(root.into());
    }
    ArchiveCache::new(state_root.join("cache"))
}

pub(crate) fn verified_package_archive(
    store: &Store,
    cache: &ArchiveCache,
    package_id: &str,
) -> Result<Option<PathBuf>> {
    let pin: Option<String> = store
        .connection
        .query_row(
            "SELECT archive_blake3 FROM managed_packages WHERE id=?1",
            [package_id],
            |row| row.get(0),
        )
        .optional()?;
    let Some(pin) = pin else {
        return Ok(None);
    };
    let pin = pin.strip_prefix("blake3:").unwrap_or(&pin);
    let Ok(digest) = ArchiveDigest::new(pin) else {
        return Ok(None);
    };
    let Some(metadata) = package_metadata(&store.connection, package_id)? else {
        return cache.cached_package_pin(None, digest.as_str());
    };
    let (Some(catalog), Some(version), Some(source)) =
        (metadata.catalog, metadata.version, metadata.source)
    else {
        return cache.cached_package_pin(None, digest.as_str());
    };
    let Some(url) = source_cache_url(&source)? else {
        return cache.cached_package_pin(None, digest.as_str());
    };
    let key = CacheKey::new(
        &catalog.game_id,
        &catalog.mod_id,
        &version,
        &url,
        digest.as_str(),
    );
    cache.cached_package_pin(Some(&key), digest.as_str())
}

fn has_column(connection: &Connection, table: &str, name: &str) -> Result<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info(?1) WHERE name=?2)",
        params![table, name],
        |row| row.get(0),
    )?)
}
