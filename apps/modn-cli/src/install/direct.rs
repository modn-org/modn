use super::{ensure_reviewed, print_dry_run, read_selections};
use crate::commands::InstallArgs;
use crate::download::nexus_download;
use crate::modules::content_root_appdata;
use crate::nexus_auth;
use crate::nxm::{declared_domain, games_for_domain, parse_direct};
use crate::progress::Progress;
use crate::state_access::{InstallationAccess, ManagerState};
use anyhow::{bail, Context, Result};
use modn_core::acquisition::{CacheUse, NexusFileRef, Origin};
use modn_core::buckets::PackageSource;
use modn_core::error::{coded, ErrorCode};
use modn_core::history::{HistoryContext, StandalonePackage};
use modn_core::manager_roots::ManagerRoots;
use modn_core::plan_document::PlanDocument;
use modn_core::planning::{preview, preview_fomod_install, PlanRequest};
use modn_core::progress::ProgressEvent;
use modn_core::transactions::NexusProvenance;
use std::path::Path;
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
    let selected = ManagerState::load(roots)?
        .for_installation(roots, args.path.clone(), Some(&game_id))?
        .open(access)?;
    let mut store = selected.store;
    if let Some(store) = store.as_mut() {
        store.set_control(progress.control().clone());
    }
    let game = selected.root;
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
    let appdata = content_root_appdata(roots, &game_id)?;
    let mut choices = None;
    let report = if let Some(selections) = &args.fomod {
        let previewed = preview_fomod_install(
            store.as_ref(),
            roots,
            &game_id,
            &game,
            &acquired.path,
            &read_selections(selections.as_deref())?,
            appdata.as_deref(),
        )?;
        choices = Some(previewed.choices);
        previewed.plan
    } else {
        preview(
            &PlanRequest::new(roots, &game_id, &game, &acquired.path)
                .with_store(store.as_ref())
                .with_appdata(appdata.as_deref())
                .with_approved(&args.allow_executable),
        )?
    };
    if args.dry_run {
        let document = PlanDocument::new(report)?;
        print_dry_run(&document, choices.as_deref(), json)?;
        return Ok(());
    }
    if let Some(review) = &args.review {
        ensure_reviewed(review, &report)?;
    }
    let stem = Path::new(file.file_name())
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("nexus-mod")
        .to_owned();
    let mut standalone = StandalonePackage::new(
        stem,
        PackageSource::Nexus {
            game_domain: file.game_domain().as_str().to_owned(),
            mod_id: file.mod_id(),
            file_id: file.file_id(),
            file_name: file.file_name().to_owned(),
        },
    );
    standalone.version = clean(acquired.metadata.version());
    let history = HistoryContext::new(game_id, game.clone()).with_standalone(standalone);
    let store = store
        .as_mut()
        .expect("approved installation opens writable state");
    store.set_history_context(history);
    let package = store.install_operations_zip_with_nexus(
        &game,
        &acquired.path,
        &report,
        &provenance,
        &args.allow_executable,
    )?;
    let operation_id = store.committed_operation_id().map(str::to_owned);
    if json {
        let mut result = serde_json::to_value(&package)?;
        if let Some(operation_id) = operation_id {
            result["operation_id"] = serde_json::Value::String(operation_id);
        }
        println!("{}", serde_json::to_string_pretty(&result)?);
    } else {
        println!(
            "Installed {} ({} owned files)",
            package.id,
            package.files.len()
        );
    }
    Ok(())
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
