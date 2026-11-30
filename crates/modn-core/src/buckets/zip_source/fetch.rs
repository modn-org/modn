//! Download and unpack one catalog ZIP into staging.
//!
//! The body and each entry are bounded before extraction, so a hostile archive
//! cannot fill the disk or expand without limit.

use super::{
    MAX_CATALOG_ENTRY_BYTES, MAX_CATALOG_EXPANSION_RATIO, MAX_CATALOG_UNCOMPRESSED_BYTES,
    MAX_CATALOG_ZIP_BYTES,
};
use crate::archive;
use anyhow::{bail, Context, Result};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::Path;

/// Copy one catalog ZIP body into `path` within the size limit.
pub(super) fn download_to(path: &Path, mut reader: impl Read) -> Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    let copied = io::copy(
        &mut reader.by_ref().take(MAX_CATALOG_ZIP_BYTES + 1),
        &mut file,
    )?;
    if copied > MAX_CATALOG_ZIP_BYTES {
        bail!("catalog ZIP download exceeds the 256 MiB size limit");
    }
    file.sync_all()?;
    Ok(())
}

fn check_entry_limits(path: &Path) -> Result<()> {
    let inspection = archive::inspect(path)?;
    if inspection.total_uncompressed_bytes > MAX_CATALOG_UNCOMPRESSED_BYTES {
        bail!("catalog ZIP exceeds the 1 GiB uncompressed size limit");
    }
    let mut zip = zip::ZipArchive::new(File::open(path)?).context("invalid ZIP catalog")?;
    for file in &inspection.files {
        if file.bytes > MAX_CATALOG_ENTRY_BYTES {
            bail!(
                "catalog ZIP entry exceeds the 64 MiB size limit: {}",
                file.entry
            );
        }
        let name = file.original_entry.as_deref().unwrap_or(&file.entry);
        if name.contains('\\') {
            bail!("catalog ZIP entry uses a backslash separator: {name:?}");
        }
        let entry = zip
            .by_name(name)
            .with_context(|| format!("cannot read catalog ZIP entry {name}"))?;
        let compressed = entry.compressed_size();
        let ratio = file.bytes / compressed.max(1);
        if file.bytes > 0 && ratio > MAX_CATALOG_EXPANSION_RATIO {
            bail!(
                "catalog ZIP entry exceeds the expansion ratio limit: {}",
                file.entry
            );
        }
    }
    Ok(())
}

/// Extract one bounded catalog ZIP into `stage`.
pub(super) fn extract_catalog(path: &Path, stage: &Path) -> Result<()> {
    check_entry_limits(path)?;
    let inspection = archive::inspect(path)?;
    fs::create_dir(stage)?;
    let mut zip = zip::ZipArchive::new(File::open(path)?).context("invalid ZIP catalog")?;
    for file in inspection.files {
        let target = stage.join(&file.entry);
        fs::create_dir_all(target.parent().context("missing catalog entry parent")?)?;
        let mut input = zip.by_name(file.original_entry.as_deref().unwrap_or(&file.entry))?;
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)?;
        let copied = io::copy(&mut input.by_ref().take(file.bytes + 1), &mut output)?;
        if copied != file.bytes {
            bail!("catalog ZIP extraction size mismatch: {}", file.entry);
        }
        output.sync_all()?;
    }
    Ok(())
}
