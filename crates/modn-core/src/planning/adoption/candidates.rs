//! Read-only matching of unmanaged game files against candidate archives (#250).

use crate::archive::{inspect, ArchiveFormat};
use crate::manager_roots::ManagerRoots;
use crate::planning::{preview, PlanIssue, PlanRequest, PlanStatus, PreviewMode};
use crate::state::Store;
use anyhow::{Context, Result};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};
use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};

/// An archive to match, with the catalog release it came from, if known.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CandidateSource {
    /// The local archive.
    pub archive: PathBuf,
    /// The catalog mod whose verified cache entry this archive is.
    pub mod_id: Option<String>,
    /// The catalog version of that cache entry.
    pub version: Option<String>,
}

impl CandidateSource {
    /// A user-supplied archive without catalog provenance.
    #[must_use]
    pub fn archive(archive: PathBuf) -> Self {
        Self {
            archive,
            mod_id: None,
            version: None,
        }
    }

    /// A verified cache entry of catalog release `mod_id` `version`.
    #[must_use]
    pub fn cached(archive: PathBuf, mod_id: String, version: String) -> Self {
        Self {
            archive,
            mod_id: Some(mod_id),
            version: Some(version),
        }
    }
}

/// What Modn observed at one planned destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum FileEvidence {
    /// The file has the archive member's size and CRC-32.
    Crc32Match,
    /// The file has the member's size but another CRC-32.
    Crc32Mismatch,
    /// The file has another size.
    SizeMismatch,
    /// No regular file is at the destination.
    Missing,
    /// A managed package already owns the destination.
    Managed,
}

/// How well the archive explains the files on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Confidence {
    /// Every planned file is unmanaged and matches size and CRC-32.
    Exact,
    /// Some planned files match.
    Partial,
    /// No planned file matches, or the game module cannot plan the archive.
    None,
}

/// One planned destination and its evidence.
#[expect(missing_docs, reason = "Field names state their meaning")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct CandidateFile {
    pub root: String,
    pub destination: String,
    pub evidence: FileEvidence,
}

/// The match of one candidate archive. It is evidence, not approval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct AdoptionCandidate {
    /// The archive path, to pass to `modn adopt`.
    pub archive: PathBuf,
    /// BLAKE3 of the archive.
    pub archive_blake3: String,
    /// Catalog mod of a verified cache entry.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mod_id: Option<String>,
    /// Catalog version of a verified cache entry.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// The overall match.
    pub confidence: Confidence,
    /// Planned files whose size and CRC-32 match.
    pub matched: usize,
    /// Planned files.
    pub total: usize,
    /// Evidence per planned file, in plan order.
    pub files: Vec<CandidateFile>,
    /// Why the game module cannot plan the archive for adoption.
    pub blockers: Vec<PlanIssue>,
}

/// Match each candidate archive against the files under `game`.
///
/// Modn reads file sizes and CRC-32 values and never writes. The CRC-32 is
/// only evidence: `modn adopt` still verifies every file's bytes before it
/// records ownership. The result is sorted by confidence, then by the number
/// of matching files, then by archive path.
pub fn adoption_candidates(
    store: &Store,
    roots: &ManagerRoots,
    game_id: &str,
    game: &Path,
    sources: &[CandidateSource],
    appdata: Option<&Path>,
) -> Result<Vec<AdoptionCandidate>> {
    let mut candidates = Vec::new();
    for source in sources {
        candidates.push(candidate(store, roots, game_id, game, source, appdata)?);
    }
    candidates.sort_by(|a, b| {
        (a.confidence, std::cmp::Reverse(a.matched), &a.archive).cmp(&(
            b.confidence,
            std::cmp::Reverse(b.matched),
            &b.archive,
        ))
    });
    Ok(candidates)
}

fn candidate(
    store: &Store,
    roots: &ManagerRoots,
    game_id: &str,
    game: &Path,
    source: &CandidateSource,
    appdata: Option<&Path>,
) -> Result<AdoptionCandidate> {
    let format = inspect(&source.archive)?.format;
    let plan = preview(
        &PlanRequest::new(roots, game_id, game, &source.archive)
            .with_mode(PreviewMode::Adoption)
            .with_appdata(appdata),
    )?;
    let mut result = AdoptionCandidate {
        archive: source.archive.clone(),
        archive_blake3: plan.archive_blake3.clone(),
        mod_id: source.mod_id.clone(),
        version: source.version.clone(),
        confidence: Confidence::None,
        matched: 0,
        total: plan.operations.len(),
        files: Vec::new(),
        blockers: plan.blockers.clone(),
    };
    if plan.status == PlanStatus::Blocked {
        return Ok(result);
    }
    let managed = store.managed_claim_keys(&plan.game_installation, None)?;
    let crcs = member_crcs(&source.archive, format)?;
    for operation in &plan.operations {
        let root = match operation.root.as_str() {
            "content" => plan
                .content_root
                .as_deref()
                .context("a content operation needs a content root")?,
            _ => plan.game_installation.as_path(),
        };
        let evidence = observe(
            &managed,
            &operation.root,
            &root.join(&operation.destination),
            &operation.destination,
            operation.bytes,
            crcs.get(&operation.source).copied(),
        )?;
        if evidence == FileEvidence::Crc32Match {
            result.matched += 1;
        }
        result.files.push(CandidateFile {
            root: operation.root.clone(),
            destination: operation.destination.clone(),
            evidence,
        });
    }
    result.confidence = if result.matched == 0 {
        Confidence::None
    } else if result.matched == result.total {
        Confidence::Exact
    } else {
        Confidence::Partial
    };
    Ok(result)
}

fn observe(
    managed: &BTreeSet<String>,
    root: &str,
    path: &Path,
    destination: &str,
    bytes: u64,
    expected_crc: Option<u32>,
) -> Result<FileEvidence> {
    let key = format!("{root}:{}", crate::transactions::ownership_key(destination));
    if managed.contains(&key) {
        return Ok(FileEvidence::Managed);
    }
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => metadata,
        Ok(_) => return Ok(FileEvidence::Missing),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(FileEvidence::Missing),
        Err(error) => return Err(error.into()),
    };
    if metadata.len() != bytes {
        return Ok(FileEvidence::SizeMismatch);
    }
    let mut hasher = crc32fast::Hasher::new();
    let mut input = BufReader::new(File::open(path)?);
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = input.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(if Some(hasher.finalize()) == expected_crc {
        FileEvidence::Crc32Match
    } else {
        FileEvidence::Crc32Mismatch
    })
}

/// The CRC-32 that each archive member's header records, by normalized entry.
fn member_crcs(archive: &Path, format: ArchiveFormat) -> Result<HashMap<String, u32>> {
    let mut crcs = HashMap::new();
    match format {
        ArchiveFormat::SevenZ => {
            let reader =
                sevenz_rust2::ArchiveReader::open(archive, sevenz_rust2::Password::empty())
                    .context("invalid or encrypted 7z archive")?;
            for entry in &reader.archive().files {
                if entry.has_crc {
                    crcs.insert(entry.name.replace('\\', "/"), entry.crc as u32);
                }
            }
        }
        ArchiveFormat::Zip | ArchiveFormat::Jar => {
            let mut reader = zip::ZipArchive::new(BufReader::new(File::open(archive)?))
                .context("invalid ZIP/JAR archive")?;
            for index in 0..reader.len() {
                let entry = reader.by_index_raw(index)?;
                crcs.insert(entry.name().replace('\\', "/"), entry.crc32());
            }
        }
    }
    Ok(crcs)
}

#[cfg(test)]
#[path = "candidates_tests.rs"]
mod tests;
