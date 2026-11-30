//! Fetch a published pack from `github:<owner>/<repo>@<tag>` or from a peer
//! ticket, and check its signature before Modn reads it.

use super::github;
use super::module::{self, FetchedModule};
use super::peer::{Network, PeerAssets};
use super::publish::{PACK_ASSET, PUBLIC_KEY_ASSET, SIGNATURE_ASSET};
use anyhow::{Context, Result};
use iroh_blobs::ticket::BlobTicket;
use modn_core::buckets::{
    verify_signed_bytes, CatalogPublicKey, Pack, PackTrust, SignerCheck, MAX_PACK_BYTES,
    PACK_MODULE_MANIFEST,
};
use modn_core::error::{coded, ErrorCode};
use modn_core::manager_roots::ManagerRoots;
use modn_core::progress::{interrupt_token, OperationControl};
use std::path::PathBuf;
use tempfile::TempDir;

const MAX_SIGNATURE_BYTES: u64 = 8 * 1024;
const MAX_MODULE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_ARCHIVE_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// A fetched pack with the archives that its release uploads.
pub(super) struct Fetched {
    pub(super) bytes: Vec<u8>,
    pub(super) archives: Vec<PathBuf>,
    pub(super) module: Option<FetchedModule>,
    _folder: TempDir,
}

/// Where a remote pack lives.
pub(super) enum Remote<'a> {
    GitHub { repository: &'a str, tag: &'a str },
    Peer(Box<BlobTicket>),
}

/// The named assets of one published pack.
pub(super) trait AssetSource {
    /// Download the asset `name` to `file`; `None` when the source lacks it.
    fn download(&mut self, name: &str, file: PathBuf, limit: u64) -> Result<Option<PathBuf>>;

    /// Refuse the archive `name` before its download when the source knows
    /// that its content differs from the pack pin.
    fn check_pin(&self, _name: &str, _pin: &str) -> Result<()> {
        Ok(())
    }
}

/// The remote pack that `target` names, if any.
pub(super) fn reference(target: &str) -> Option<Remote<'_>> {
    if let Some((repository, tag)) = target
        .strip_prefix("github:")
        .and_then(|rest| rest.split_once('@'))
    {
        return Some(Remote::GitHub { repository, tag });
    }
    target
        .parse::<BlobTicket>()
        .ok()
        .map(|ticket| Remote::Peer(Box::new(ticket)))
}

pub(super) fn fetch(
    remote: &Remote<'_>,
    relays: &[String],
    allow_unsigned: bool,
    roots: &ManagerRoots,
    control: &OperationControl,
) -> Result<Fetched> {
    match remote {
        Remote::GitHub { repository, tag } => {
            github::check_repository(repository)?;
            github::check_tag(tag)?;
            let mut source = GitHubAssets(github::release_assets(repository, tag)?);
            let reference = format!("github:{repository}@{tag}");
            fetch_from(&mut source, &reference, repository, allow_unsigned, roots)
        }
        Remote::Peer(ticket) => {
            let mut source =
                PeerAssets::connect(ticket, &Network::new(relays)?, control, interrupt_token())?;
            let publisher = format!("iroh:{}", ticket.addr().id);
            let reference = format!("shared by {publisher}");
            fetch_from(&mut source, &reference, &publisher, allow_unsigned, roots)
        }
    }
}

struct GitHubAssets(Vec<github::Asset>);

impl AssetSource for GitHubAssets {
    fn download(&mut self, name: &str, file: PathBuf, limit: u64) -> Result<Option<PathBuf>> {
        let Some(asset) = self.0.iter().find(|asset| asset.name == name) else {
            return Ok(None);
        };
        github::download(&asset.browser_download_url, &file, limit)?;
        Ok(Some(file))
    }
}

/// Download and check a pack from `source`. `publisher` keys the
/// trust-on-first-use signer record.
pub(super) fn fetch_from(
    source: &mut dyn AssetSource,
    reference: &str,
    publisher: &str,
    allow_unsigned: bool,
    roots: &ManagerRoots,
) -> Result<Fetched> {
    let folder = tempfile::tempdir().context("create a folder for the pack download")?;
    let pack_file = source
        .download(
            PACK_ASSET,
            folder.path().join(PACK_ASSET),
            MAX_PACK_BYTES as u64,
        )?
        .ok_or_else(|| {
            coded(
                ErrorCode::ModNotFound,
                format!("the pack {reference} has no {PACK_ASSET}"),
            )
        })?;
    let bytes = std::fs::read(&pack_file)?;
    let signature = source.download(
        SIGNATURE_ASSET,
        folder.path().join(SIGNATURE_ASSET),
        MAX_SIGNATURE_BYTES,
    )?;
    let public = source.download(
        PUBLIC_KEY_ASSET,
        folder.path().join(PUBLIC_KEY_ASSET),
        MAX_SIGNATURE_BYTES,
    )?;
    let signer = match (signature, public) {
        (Some(signature), Some(public)) => {
            let key_text = std::fs::read_to_string(&public)?;
            let checked = CatalogPublicKey::parse(&key_text)
                .and_then(|key| {
                    verify_signed_bytes(&key, &bytes, &std::fs::read_to_string(&signature)?)
                })
                .and_then(|key_id| {
                    let check = PackTrust::new(roots).check_signer(publisher, &key_text)?;
                    Ok((key_id, check))
                });
            match checked {
                Ok((key_id, check)) => {
                    if matches!(check, SignerCheck::Recorded) {
                        eprintln!(
                            "note: Modn now trusts the pack signer of {publisher} (first use)"
                        );
                    }
                    Some(key_id.to_string())
                }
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
            None
        }
        _ => {
            return Err(coded(
                ErrorCode::PackSignatureInvalid,
                format!("the pack {reference} is unsigned; pass --allow-unsigned to import it"),
            ))
        }
    };
    let pack = Pack::parse(&bytes).with_context(|| format!("read the pack {reference}"))?;
    let mut archives = Vec::new();
    for file in &pack.files {
        if let Some(entry) = pack
            .packages
            .iter()
            .find(|entry| entry.mod_id == file.mod_id)
        {
            source.check_pin(&file.asset, &entry.blake3)?;
        }
        let archive = source
            .download(
                &file.asset,
                folder.path().join(&file.asset),
                MAX_ARCHIVE_BYTES,
            )?
            .ok_or_else(|| {
                coded(
                    ErrorCode::ArchiveRequired,
                    format!(
                        "the pack {reference} lacks the uploaded archive {}",
                        file.asset
                    ),
                )
            })?;
        archives.push(archive);
    }
    let module = match &pack.module {
        Some(entry) => {
            let directory = module::folder(folder.path());
            std::fs::create_dir_all(&directory)?;
            for (asset, name) in [
                (
                    PACK_MODULE_MANIFEST.to_owned(),
                    PACK_MODULE_MANIFEST.to_owned(),
                ),
                (entry.script_asset(), entry.entrypoint.clone()),
            ] {
                source
                    .download(&asset, directory.join(name), MAX_MODULE_BYTES)?
                    .ok_or_else(|| {
                        coded(
                            ErrorCode::ArchiveRequired,
                            format!("the pack {reference} lacks the module asset {asset}"),
                        )
                    })?;
            }
            Some(FetchedModule { directory, signer })
        }
        None => None,
    };
    Ok(Fetched {
        bytes,
        archives,
        module,
        _folder: folder,
    })
}
