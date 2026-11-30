//! FOMOD installer resolution (issue #248).
//!
//! Modn reads `fomod/ModuleConfig.xml` as untrusted metadata. It evaluates
//! steps, groups, flags and conditional installs deterministically, then
//! returns the archive files and their destinations. It never runs installer
//! scripts and never writes; the resolved files go through the normal plan,
//! review and transaction path.

mod config;
mod eval;
mod schema;
mod xml;

pub use schema::{
    ConditionSchema, FlagValue, GroupSchema, InstallerSchema, OptionSchema, StepSchema, TypePattern,
};

use crate::archive::{validated_name, ArchiveFile, ArchiveFormat, Inspection};
use crate::error::{coded, ErrorCode};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

const MAX_CONFIG_BYTES: u64 = 4 * 1024 * 1024;
const CONFIG_SUFFIX: &str = "fomod/moduleconfig.xml";

/// Explicit installer choices: step name, then group name, then option names.
///
/// A group without an entry takes the default: its required and recommended
/// options, or its first usable option when the group needs one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct Selections {
    /// Chosen option names by step and group.
    #[serde(default)]
    pub steps: BTreeMap<String, BTreeMap<String, Vec<String>>>,
}

/// The options chosen in one group, in the installer's display order.
#[expect(missing_docs, reason = "Field names state their meaning")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Choice {
    pub step: String,
    pub group: String,
    pub plugins: Vec<String>,
}

/// One archive file and the destination the installer gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResolvedFile {
    /// The real archive entry.
    pub(crate) source: String,
    /// The installer destination, relative to the mod's install root.
    pub(crate) destination: String,
    pub(crate) bytes: u64,
}

/// The evaluated installer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Resolution {
    pub(crate) choices: Vec<Choice>,
    pub(crate) files: Vec<ResolvedFile>,
}

impl Resolution {
    /// An inspection whose entries are the installer destinations, so the game
    /// module plans the installer output as it plans any archive layout.
    pub(crate) fn virtual_inspection(&self, real: &Inspection) -> Inspection {
        let mut files: Vec<ArchiveFile> = self
            .files
            .iter()
            .map(|file| ArchiveFile {
                entry: file.destination.clone(),
                original_entry: None,
                bytes: file.bytes,
            })
            .collect();
        files.sort_by(|a, b| a.entry.cmp(&b.entry));
        Inspection {
            archive: real.archive.clone(),
            format: real.format,
            blake3: real.blake3.clone(),
            total_uncompressed_bytes: files.iter().map(|file| file.bytes).sum(),
            files,
            metadata_only: true,
        }
    }

    /// The real archive entry behind each installer destination.
    pub(crate) fn sources(&self) -> HashMap<&str, &str> {
        self.files
            .iter()
            .map(|file| (file.destination.as_str(), file.source.as_str()))
            .collect()
    }
}

/// The installer config entry of `inspection`, if the archive has one.
///
/// More than one installer is refused, because the choice would be a guess.
pub(crate) fn locate(inspection: &Inspection) -> Result<Option<&ArchiveFile>> {
    let mut found = inspection.files.iter().filter(|file| {
        let lower = file.entry.to_lowercase();
        lower == CONFIG_SUFFIX || lower.ends_with(&format!("/{CONFIG_SUFFIX}"))
    });
    let first = found.next();
    if found.next().is_some() {
        return Err(coded(
            ErrorCode::ArchiveInvalid,
            "the archive holds more than one FOMOD installer",
        ));
    }
    Ok(first)
}

/// Read the installer config bytes from `archive`.
pub(crate) fn read_config(
    archive: &Path,
    inspection: &Inspection,
    entry: &ArchiveFile,
) -> Result<Vec<u8>> {
    if entry.bytes > MAX_CONFIG_BYTES {
        bail!("the FOMOD installer XML is larger than 4 MiB");
    }
    let name = entry.original_entry.as_deref().unwrap_or(&entry.entry);
    let bytes = match inspection.format {
        ArchiveFormat::SevenZ => {
            let mut reader =
                sevenz_rust2::ArchiveReader::open(archive, sevenz_rust2::Password::empty())
                    .context("invalid or encrypted 7z archive")?;
            reader
                .read_file(name)
                .context("cannot read the FOMOD installer XML")?
        }
        ArchiveFormat::Zip | ArchiveFormat::Jar => {
            let mut reader = zip::ZipArchive::new(BufReader::new(File::open(archive)?))
                .context("invalid ZIP/JAR archive")?;
            let mut input = reader
                .by_name(name)
                .context("cannot read the FOMOD installer XML")?;
            let mut bytes = Vec::new();
            (&mut input)
                .take(MAX_CONFIG_BYTES + 1)
                .read_to_end(&mut bytes)?;
            bytes
        }
    };
    if bytes.len() as u64 != entry.bytes {
        bail!("the FOMOD installer XML changed size while it was read");
    }
    Ok(bytes)
}

/// Describe the FOMOD installer of `archive` for an option wizard.
///
/// The result lists every step, group and option with its conditions, and the
/// choices that the defaults make. It reads the archive and writes nothing.
pub fn installer_schema(archive: &Path) -> Result<InstallerSchema> {
    find_installer_schema(archive)?.ok_or_else(|| {
        coded(
            ErrorCode::InvalidArguments,
            "the archive has no FOMOD installer (fomod/ModuleConfig.xml)",
        )
    })
}

/// Like [`installer_schema`], but `None` when `archive` has no installer.
pub fn find_installer_schema(archive: &Path) -> Result<Option<InstallerSchema>> {
    let inspection = crate::archive::inspect(archive)?;
    let Some(entry) = locate(&inspection)? else {
        return Ok(None);
    };
    let bytes = read_config(archive, &inspection, entry)?;
    schema_of(&inspection, entry, &bytes).map(Some)
}

fn schema_of(
    inspection: &Inspection,
    entry: &ArchiveFile,
    bytes: &[u8],
) -> Result<InstallerSchema> {
    let invalid = |error: anyhow::Error| coded(ErrorCode::ArchiveInvalid, format!("{error:#}"));
    let root = xml::decode(bytes)
        .and_then(|text| xml::parse(&text))
        .map_err(invalid)?;
    let config = config::parse(&root).map_err(invalid)?;
    let (defaults, defaults_error) = match resolve(inspection, entry, bytes, &Selections::default())
    {
        Ok(resolution) => (Some(resolution.choices), None),
        Err(error) => (None, Some(format!("{error:#}"))),
    };
    Ok(InstallerSchema {
        installer: entry.entry.clone(),
        steps: schema::describe(&config),
        defaults,
        defaults_error,
    })
}

/// Evaluate the installer `config` of `inspection` with `selections`.
pub(crate) fn resolve(
    inspection: &Inspection,
    config_entry: &ArchiveFile,
    config: &[u8],
    selections: &Selections,
) -> Result<Resolution> {
    let invalid = |error: anyhow::Error| coded(ErrorCode::ArchiveInvalid, format!("{error:#}"));
    let root = xml::decode(config)
        .and_then(|text| xml::parse(&text))
        .map_err(invalid)?;
    let config = config::parse(&root).map_err(invalid)?;
    let evaluation = eval::evaluate(&config, selections)
        .map_err(|error| coded(ErrorCode::InvalidArguments, format!("{error:#}")))?;
    let base = config_entry
        .entry
        .rsplitn(3, '/')
        .nth(2)
        .map_or_else(String::new, |folder| format!("{folder}/"));
    let files = expand(inspection, &base, &evaluation.items).map_err(invalid)?;
    if files.is_empty() {
        return Err(coded(
            ErrorCode::InvalidArguments,
            "the chosen FOMOD options install no files",
        ));
    }
    Ok(Resolution {
        choices: evaluation.choices,
        files,
    })
}

/// Map install items to archive files. A later item, or one with a higher
/// `priority`, replaces an earlier item at the same destination.
fn expand(
    inspection: &Inspection,
    base: &str,
    items: &[config::FileItem],
) -> Result<Vec<ResolvedFile>> {
    let fomod_folder: Vec<String> = segments(&format!("{base}fomod"));
    let entries: Vec<(Vec<String>, &ArchiveFile)> = inspection
        .files
        .iter()
        .map(|file| (segments(&file.entry), file))
        .collect();
    let mut ranked: Vec<(i64, usize, ResolvedFile)> = Vec::new();
    for item in items {
        let source = segments(&format!("{base}{}", relative(&item.source)?));
        if item.folder {
            let prefix = match item.destination.as_deref() {
                Some(destination) => relative(destination)?,
                None => relative(&item.source)?,
            };
            for (key, file) in &entries {
                if !key.starts_with(&source) || key.starts_with(&fomod_folder) {
                    continue;
                }
                let inner: Vec<&str> = file.entry.split('/').skip(source.len()).collect();
                let destination = join(&prefix, &inner.join("/"));
                ranked.push((item.priority, ranked.len(), resolved(file, destination)?));
            }
        } else {
            let (_, file) = entries
                .iter()
                .find(|(key, _)| *key == source)
                .with_context(|| {
                    format!(
                        "the FOMOD file is missing from the archive: {}",
                        item.source
                    )
                })?;
            let destination = match item.destination.as_deref() {
                Some(destination) if !relative(destination)?.is_empty() => relative(destination)?,
                Some(_) => file
                    .entry
                    .rsplit('/')
                    .next()
                    .unwrap_or(&file.entry)
                    .to_owned(),
                None => relative(&item.source)?,
            };
            ranked.push((item.priority, ranked.len(), resolved(file, destination)?));
        }
    }
    ranked.sort_by_key(|(priority, order, _)| (*priority, *order));
    let mut by_destination: BTreeMap<String, ResolvedFile> = BTreeMap::new();
    for (_, _, file) in ranked {
        by_destination.insert(file.destination.to_lowercase(), file);
    }
    let mut seen_sources = HashMap::new();
    for file in by_destination.values() {
        if let Some(other) = seen_sources.insert(file.source.as_str(), file.destination.as_str()) {
            bail!(
                "the FOMOD installer copies {} to both {other} and {}; Modn installs each archive file once",
                file.source,
                file.destination
            );
        }
    }
    Ok(by_destination.into_values().collect())
}

fn resolved(file: &ArchiveFile, destination: String) -> Result<ResolvedFile> {
    let destination = validated_name(&destination)
        .with_context(|| format!("unsafe FOMOD destination: {destination}"))?;
    Ok(ResolvedFile {
        source: file.entry.clone(),
        destination,
        bytes: file.bytes,
    })
}

/// A FOMOD path with `/` separators, without `.` or empty segments.
fn relative(path: &str) -> Result<String> {
    let mut segments = Vec::new();
    for segment in path.split(['/', '\\']) {
        match segment {
            "" | "." => {}
            ".." => bail!("a FOMOD path leaves the archive: {path}"),
            segment => segments.push(segment),
        }
    }
    Ok(segments.join("/"))
}

/// Lower-case path segments, compared without regard to case.
fn segments(path: &str) -> Vec<String> {
    path.split('/')
        .filter(|segment| !segment.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn join(prefix: &str, inner: &str) -> String {
    if prefix.is_empty() {
        inner.to_owned()
    } else {
        format!("{prefix}/{inner}")
    }
}

#[cfg(test)]
#[path = "fomod_tests.rs"]
mod tests;
