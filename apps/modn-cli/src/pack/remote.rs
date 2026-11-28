//! Fetch a published pack from `github:<owner>/<repo>@<tag>` and check its
//! signature before Modn reads it.

use super::github;
use super::publish::{PACK_ASSET, PUBLIC_KEY_ASSET, SIGNATURE_ASSET};
use anyhow::{Context, Result};
use modn_core::buckets::{
    verify_signed_bytes, CatalogPublicKey, Pack, PackTrust, SignerCheck, MAX_PACK_BYTES,
};
use modn_core::error::{coded, ErrorCode};
use modn_core::manager_roots::ManagerRoots;
use std::path::PathBuf;
use tempfile::TempDir;

const MAX_SIGNATURE_BYTES: u64 = 8 * 1024;
const MAX_ARCHIVE_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// A fetched pack with the archives that its release uploads.
pub(super) struct Fetched {
    pub(super) bytes: Vec<u8>,
    pub(super) archives: Vec<PathBuf>,
    _folder: TempDir,
}

/// The repository and tag of a `github:<owner>/<repo>@<tag>` target.
pub(super) fn reference(target: &str) -> Option<(&str, &str)> {
    target.strip_prefix("github:")?.split_once('@')
}

pub(super) fn fetch(
    repository: &str,
    tag: &str,
    allow_unsigned: bool,
    roots: &ManagerRoots,
) -> Result<Fetched> {
    github::check_repository(repository)?;
    github::check_tag(tag)?;
    let assets = github::release_assets(repository, tag)?;
    let folder = tempfile::tempdir().context("create a folder for the pack download")?;
    let download = |name: &str, limit: u64| -> Result<Option<PathBuf>> {
        let Some(asset) = assets.iter().find(|asset| asset.name == name) else {
            return Ok(None);
        };
        let file = folder.path().join(name);
        github::download(&asset.browser_download_url, &file, limit)?;
        Ok(Some(file))
    };
    let reference = format!("github:{repository}@{tag}");
    let pack_file = download(PACK_ASSET, MAX_PACK_BYTES as u64)?.ok_or_else(|| {
        coded(
            ErrorCode::ModNotFound,
            format!("the release {reference} has no {PACK_ASSET}"),
        )
    })?;
    let bytes = std::fs::read(&pack_file)?;
    let signature = download(SIGNATURE_ASSET, MAX_SIGNATURE_BYTES)?;
    let public = download(PUBLIC_KEY_ASSET, MAX_SIGNATURE_BYTES)?;
    match (signature, public) {
        (Some(signature), Some(public)) => {
            let key_text = std::fs::read_to_string(&public)?;
            let checked = CatalogPublicKey::parse(&key_text)
                .and_then(|key| {
                    verify_signed_bytes(&key, &bytes, &std::fs::read_to_string(&signature)?)
                })
                .and_then(|_| PackTrust::new(roots).check_signer(repository, &key_text));
            match checked {
                Ok(SignerCheck::Recorded) => {
                    eprintln!("note: Modn now trusts the pack signer of {repository} (first use)");
                }
                Ok(_) => {}
                Err(error) => {
                    return Err(coded(
                        ErrorCode::PackSignatureInvalid,
                        format!("the pack {reference} failed its signature check: {error:#}"),
                    ))
                }
            }
        }
        _ if allow_unsigned => {
            eprintln!("warning: the pack {reference} is unsigned; --allow-unsigned imports it");
        }
        _ => {
            return Err(coded(
                ErrorCode::PackSignatureInvalid,
                format!("the pack {reference} is unsigned; pass --allow-unsigned to import it"),
            ))
        }
    }
    let pack = Pack::parse(&bytes).with_context(|| format!("read the pack {reference}"))?;
    let mut archives = Vec::new();
    for file in &pack.files {
        let archive = download(&file.asset, MAX_ARCHIVE_BYTES)?.ok_or_else(|| {
            coded(
                ErrorCode::ArchiveRequired,
                format!(
                    "the release {reference} lacks the uploaded archive {}",
                    file.asset
                ),
            )
        })?;
        archives.push(archive);
    }
    Ok(Fetched {
        bytes,
        archives,
        _folder: folder,
    })
}
