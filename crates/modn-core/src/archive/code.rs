use super::{inspect, ArchiveFormat};
use crate::planning::InstallPlan;
use anyhow::{bail, Context, Result};
use image::Image;
use serde::Serialize;
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

mod image;

#[cfg(test)]
mod tests;

const READ_LIMIT: u64 = 64 * 1024 * 1024;
const LINUX_PROGRAM: &[u8] = b"\x7fELF";

/// The destinations of a plan that hold program code.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct CodeFiles {
    /// .NET libraries, which a mod loader runs inside the game.
    pub plugins: Vec<String>,
    /// Native libraries, which the game process can load by itself.
    pub native: Vec<String>,
}

enum Kind {
    Plugin,
    Native,
}

/// Find the libraries that `plan` places from the ZIP file `archive`.
///
/// A library is a plug-in only when its headers describe a .NET library with
/// no native start code, export or thread callback. Every other `.dll` counts
/// as native, and so do `.asi`, `.so` and `.dylib` files and Windows or Linux
/// program files under another name. An `.exe` file is in no list, because the
/// game module asks for its approval. This reads files and runs nothing.
///
/// # Errors
///
/// Returns an error when `archive` is not a readable ZIP file or has no entry
/// that the plan names.
pub fn code_files(archive: &Path, plan: &InstallPlan) -> Result<CodeFiles> {
    let mut found = CodeFiles::default();
    let inspection = inspect(archive)?;
    if inspection.format != ArchiveFormat::Zip {
        bail!("the archive is not a ZIP file");
    }
    let names: HashMap<&str, &str> = inspection
        .files
        .iter()
        .map(|file| {
            let original = file.original_entry.as_deref().unwrap_or(&file.entry);
            (file.entry.as_str(), original)
        })
        .collect();
    let mut zip = zip::ZipArchive::new(File::open(archive)?)?;
    for operation in &plan.operations {
        let name = names
            .get(operation.source.as_str())
            .with_context(|| format!("the archive has no entry {}", operation.source))?;
        let list = match kind(&operation.destination, &mut zip.by_name(name)?)? {
            Some(Kind::Plugin) => &mut found.plugins,
            Some(Kind::Native) => &mut found.native,
            None => continue,
        };
        list.push(operation.destination.clone());
    }
    Ok(found)
}

fn kind(destination: &str, entry: &mut impl Read) -> Result<Option<Kind>> {
    let lower = destination.to_ascii_lowercase();
    let is = |extension: &str| lower.ends_with(extension);
    if is(".exe") {
        return Ok(None);
    }
    let versioned = lower.rsplit_once(".so.").is_some_and(|(_, version)| {
        version
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'.')
    });
    if versioned || is(".so") || is(".dylib") || is(".asi") {
        return Ok(Some(Kind::Native));
    }
    let mut bytes = Vec::new();
    entry.by_ref().take(4).read_to_end(&mut bytes)?;
    if bytes == LINUX_PROGRAM {
        return Ok(Some(Kind::Native));
    }
    if bytes.starts_with(b"MZ") {
        entry.take(READ_LIMIT).read_to_end(&mut bytes)?;
    }
    let whole = u64::try_from(bytes.len())? < READ_LIMIT;
    let image = Image::parse(&bytes);
    Ok(match image {
        Some(image) if whole && image.is_only_dotnet() => Some(Kind::Plugin),
        Some(_) => Some(Kind::Native),
        None => is(".dll").then_some(Kind::Native),
    })
}
