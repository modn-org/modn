use super::{install_reviewed_archive, ArchiveInput};
use crate::commands::InstallArgs;
use crate::download::nexus_download;
use crate::nexus_auth;
use crate::nxm::{declared_domain, games_for_domain, parse_direct};
use crate::progress::Progress;
use crate::state_access::{InstallationAccess, ManagerState};
use anyhow::{bail, Context, Result};
use modn_core::acquisition::{CacheUse, NexusFileRef, Origin};
use modn_core::error::{coded, ErrorCode};
use modn_core::manager_roots::ManagerRoots;
use modn_core::progress::ProgressEvent;
use modn_core::transactions::NexusProvenance;
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) fn run(
    args: &InstallArgs,
    roots: &ManagerRoots,
    requested: Option<&str>,
    json: bool,
    progress: &Progress,
) -> Result<()> {
    let now = now_secs()?;
    let link = parse_direct(&args.target, now).map_err(|error| {
        coded(
            ErrorCode::InvalidArguments,
            format!("invalid nxm link: {error:#}"),
        )
    })?;
    if !args.file.is_empty() {
        bail!("--file applies only to cataloged mods, not direct nxm:// targets");
    }
    if !args.nxm_links.is_empty() {
        bail!(
            "--nxm applies only to cataloged mods; the direct nxm:// target already names the file"
        );
    }
    if !args.companions.is_empty() {
        bail!("a direct nxm:// target cannot join a catalog stack");
    }
    if args.dry_run && !args.download {
        return Err(coded(
            ErrorCode::InvalidArguments,
            "a direct nxm:// install needs --download to preview the archive; \
             --dry-run without --download makes no network requests",
        ));
    }
    if !args.dry_run && !args.yes {
        bail!("installation writes game files; choose --dry-run or explicitly approve with --yes");
    }
    let (domain, mod_id, file_id) = (link.file.0.as_str(), link.file.1, link.file.2);
    let game_id = game_for_link(roots, requested, domain)?;
    let access = if args.dry_run {
        InstallationAccess::ArchivePreview
    } else {
        InstallationAccess::ArchiveInstall { approved: true }
    };
    let mut selected = ManagerState::load(roots)?
        .for_installation(roots, args.path.clone(), Some(&game_id))?
        .open(access)?;
    if let Some(store) = selected.store.as_mut() {
        store.set_control(progress.control().clone());
    }
    let cache = roots.archive_cache();
    let cache_use = if args.no_cache {
        CacheUse::Refresh
    } else {
        CacheUse::Reuse
    };
    let api_key = nexus_auth::load_key()?;
    let file_ref = NexusFileRef::new(domain, mod_id, file_id)?;
    if !json && !progress.enabled() {
        eprintln!("Downloading from Nexus Mods: {domain} mod {mod_id} file {file_id}");
    }
    let acquired = nexus_download::acquire_uncataloged(
        &cache,
        &file_ref,
        &api_key,
        link.grant.as_ref(),
        cache_use,
        now,
        progress.control(),
    )?;
    let file = acquired.metadata.file()?;
    let provenance = NexusProvenance::from_file(
        &file,
        clean(acquired.metadata.name()),
        clean(acquired.metadata.version()),
    )?;
    let label = format!(
        "Nexus Mods: {domain} mod {mod_id} file {file_id} ({})",
        file.file_name()
    );
    if acquired.origin == Origin::Download {
        let bytes = std::fs::metadata(&acquired.path).map_or(0, |meta| meta.len());
        progress
            .control()
            .advance(ProgressEvent::Download {
                package: Some(label),
                bytes,
                total: Some(bytes),
            })
            .map_err(|_| coded(ErrorCode::Cancelled, "cancelled"))?;
    }
    install_reviewed_archive(
        args,
        roots,
        json,
        selected,
        &acquired.path,
        ArchiveInput::Nexus(&provenance),
    )
}

fn now_secs() -> Result<u64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context("system clock is before the Unix epoch")?
        .as_secs())
}

fn game_for_link(roots: &ManagerRoots, requested: Option<&str>, domain: &str) -> Result<String> {
    if let Some(game) = requested {
        if let Some(declared) = declared_domain(roots, game) {
            if declared != domain {
                return Err(coded(
                    ErrorCode::InvalidArguments,
                    format!(
                        "game {game} declares Nexus domain {declared}, not {domain}; \
                         pass the --game for {domain}"
                    ),
                ));
            }
        }
        return Ok(game.to_owned());
    }
    match games_for_domain(roots, domain)?.as_slice() {
        [game] => Ok(game.clone()),
        [] => Err(coded(
            ErrorCode::GameNotSelected,
            format!(
                "no game module declares Nexus domain {domain}; \
                 pass --game <game-id> to install this link"
            ),
        )),
        games => Err(coded(
            ErrorCode::GameNotSelected,
            format!(
                "several games declare Nexus domain {domain} ({}); \
                 pass --game <game-id> to choose one",
                games.join(", ")
            ),
        )),
    }
}

fn clean(value: Option<&str>) -> Option<String> {
    let value = value?;
    if value.is_empty() || value.chars().count() > 1024 || value.chars().any(char::is_control) {
        None
    } else {
        Some(value.to_owned())
    }
}
