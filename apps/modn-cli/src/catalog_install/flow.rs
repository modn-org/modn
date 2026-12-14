//! The argument, consent-prompt and output flow of one catalog install.

use super::{plan_data, reference_of, refuse_unpromptable};
use crate::catalog_approval;
use crate::commands::InstallArgs;
use crate::dependency_plan;
use crate::download;
use crate::install_consent;
use crate::install_report::{self, ArchivePreview};
use crate::progress::Progress;
use crate::selection::selected_installation;
use crate::state_access::{ManagerState, ProtectedTarget};
use anyhow::{bail, Result};
use modn_core::acquisition::{CacheUse, SourceAttempt, SourcePolicy};
use modn_core::approval::Capabilities;
use modn_core::buckets::{BucketPackage, BucketSnapshot};
use modn_core::catalog_pipeline::{
    acquire_and_replan, resolve_selected_approval, CatalogPlan, PlanRefusal, PlannedRelease,
};
use modn_core::error::{coded, ErrorCode};
use modn_core::manager_roots::ManagerRoots;
use modn_core::state::Store;
use std::io;
use std::path::Path;

/// Resolve, plan, confirm and commit one catalog install.
pub(super) fn install_mod(
    selected: BucketPackage,
    catalog: &BucketSnapshot,
    args: &InstallArgs,
    roots: &ManagerRoots,
    json: bool,
    progress: &Progress,
) -> Result<()> {
    if progress.enabled() && !args.yes && !args.dry_run {
        return Err(coded(
            ErrorCode::ApprovalRequired,
            "installation writes game files; pass --yes with --progress json",
        ));
    }
    let reference_key = reference_of(&selected);
    let reference = reference_key.to_string();
    let interactive = !args.yes && !args.dry_run && !progress.enabled();
    let mut order = catalog.install_order_with(&args.companions, &selected)?;
    order.pop();
    catalog_approval::check_native_approvals(&selected, &order, args, roots)?;
    let flags = install_consent::flags(args.allow_native_injector, &args.allow_executable);
    let cache = roots.archive_cache();
    let cache_use = if args.no_cache {
        CacheUse::Refresh
    } else {
        CacheUse::Reuse
    };
    let state = ManagerState::load_deferred(roots)?;
    let selection = selected_installation(
        roots,
        state.existing(),
        args.path.clone(),
        Some(&selected.package.game),
    );
    let (game_id, installation, mut plan) = match selection {
        Ok((game_id, installation)) => {
            let plan = plan_data::plan(
                &selected,
                catalog,
                state.existing(),
                &game_id,
                &installation,
                &args.file,
                &cache,
                cache_use,
                &flags,
                &args.companions,
            )?;
            (game_id, installation, plan)
        }
        Err(error) => {
            let probe = plan_data::plan(
                &selected,
                catalog,
                None,
                &selected.package.game,
                Path::new(""),
                &args.file,
                &cache,
                cache_use,
                &flags,
                &args.companions,
            )?;
            plan_data::archive_refusals(&probe, &reference_key, &reference, args.dry_run)?;
            refuse_unpromptable(interactive, json)?;
            return Err(error);
        }
    };
    plan_data::archive_refusals(&plan, &reference_key, &reference, args.dry_run)?;
    refuse_unpromptable(interactive, json)?;
    if !args.dry_run || args.download {
        state.validate_download(
            cache.root(),
            &ProtectedTarget {
                game: Some(game_id.clone()),
                root: Some(installation.clone()),
            },
        )?;
    }
    let linked = plan_data::installing(&plan);
    download::validate_links(&args.nxm_links, &linked)?;

    if args.dry_run {
        let mut attempts = Vec::new();
        if args.download {
            let text = !json && !progress.enabled();
            let mut report = io::stderr();
            let resolver = download::resolver(&args.nxm_links, text, &mut report);
            attempts = acquire_and_replan(
                &mut plan,
                &cache,
                cache_use,
                download::transport(),
                SourcePolicy::default(),
                &resolver,
                progress.control(),
                |reuse| {
                    plan_data::plan(
                        &selected,
                        catalog,
                        state.existing(),
                        &game_id,
                        &installation,
                        &args.file,
                        &cache,
                        reuse,
                        &flags,
                        &args.companions,
                    )
                },
            )?;
        }
        return dry_run_report(
            state.existing(),
            roots,
            &plan,
            &flags,
            &args.allow_executable,
            &attempts,
            json,
        );
    }

    let conflicts = install_report::conflict_lines(&plan);
    if !conflicts.is_empty() {
        return Err(coded(
            ErrorCode::Conflict,
            format!(
                "installation blocked by declared conflicts; uninstall the installed packages first:\n  {}",
                conflicts.join("\n  ")
            ),
        ));
    }
    let members = plan.members()?;
    let stack = members.len() > 1;
    if stack {
        missing_dependency_archives(&plan, &members)?;
    } else if let Some(PlanRefusal::DependencyNotReady { reference, .. }) = plan
        .refusals
        .iter()
        .find(|refusal| matches!(refusal, PlanRefusal::DependencyNotReady { .. }))
    {
        return Err(coded(
            ErrorCode::DependencyMissing,
            format!("dependency not installed or intact: {reference}; install or restore it first"),
        ));
    }

    let ctx = super::commit::CommitContext {
        selected: &selected,
        catalog,
        args,
        roots,
        cache: &cache,
        cache_use,
        state,
        game_id: &game_id,
        installation: &installation,
        flags: &flags,
        interactive,
        progress,
        json,
    };
    if stack {
        super::commit::install_stack(&mut plan, ctx)?;
    } else {
        super::commit::install_release(&mut plan, ctx)?;
    }
    Ok(())
}

/// The member that shares a refreshable archive is also the archive of a
/// missing dependency; refuse it before any prompt or download.
fn missing_dependency_archives(plan: &CatalogPlan, members: &[&PlannedRelease]) -> Result<()> {
    let mut absent = Vec::new();
    for refusal in &plan.refusals {
        let PlanRefusal::ArchiveRequired { reference, source } = refusal else {
            continue;
        };
        if *reference == plan.selected
            || !members
                .iter()
                .any(|member| member.package.reference() == *reference)
        {
            continue;
        }
        let Some(planned) = plan
            .order
            .iter()
            .find(|planned| planned.package.reference() == *reference)
        else {
            continue;
        };
        absent.push(format!(
            "  dependency not installed: {} {}; {}",
            reference,
            planned.package.package.version,
            dependency_plan::acquisition(source)
        ));
    }
    if absent.is_empty() {
        return Ok(());
    }
    bail!(
        "archives missing for this installation (manual download required):\n{}\nPass --file once for each archive.",
        absent.join("\n")
    )
}

/// Print the dry-run report of `plan`.
fn dry_run_report(
    store: Option<&Store>,
    roots: &ManagerRoots,
    plan: &CatalogPlan,
    flags: &Capabilities,
    allow_executable: &[String],
    attempts: &[SourceAttempt],
    json: bool,
) -> Result<()> {
    let selected = resolve_selected_approval(store, roots, plan, allow_executable, flags)?;
    let check = install_consent::ApprovalCheck::from_resolution(selected.resolution);
    let archive = selected.preview.as_ref().map(|preview| ArchivePreview {
        preview,
        unapproved_declared_executables: &check.uncovered.executables,
    });
    install_report::print(plan, archive, Some(&check), attempts, json)
}
