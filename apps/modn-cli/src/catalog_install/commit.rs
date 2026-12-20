//! The confirmation prompts and commit step of one catalog install.
//!
//! The consent sequencing lives in `modn_core::catalog_pipeline`. This module
//! only formats the CLI prompts, opens the validated writable store, commits
//! the prepared consent and prints the result.

use super::plan_data;
use crate::commands::InstallArgs;
use crate::download;
use crate::install_consent;
use crate::progress::Progress;
use crate::state_access::{ManagerState, ProtectedTarget};
use anyhow::{Context, Result};
use modn_core::acquisition::{ArchiveCache, CacheUse, SourceAttempt, SourcePolicy};
use modn_core::approval::Capabilities;
use modn_core::buckets::{BucketPackage, BucketSnapshot};
use modn_core::catalog_pipeline::{
    commit_plan, prepare_release_consent, prepare_stack_consent, CatalogPlan, CommitRequest,
    PrepareConsent,
};
use modn_core::manager_roots::ManagerRoots;
use modn_core::transactions::{CatalogReference, ManagedPackage};
use std::io;
use std::path::Path;

/// Everything the commit step of one catalog install needs.
pub(super) struct CommitContext<'a> {
    pub(super) selected: &'a BucketPackage,
    pub(super) catalog: &'a BucketSnapshot,
    pub(super) args: &'a InstallArgs,
    pub(super) roots: &'a ManagerRoots,
    pub(super) cache: &'a ArchiveCache,
    pub(super) cache_use: CacheUse,
    pub(super) state: ManagerState,
    pub(super) game_id: &'a str,
    pub(super) installation: &'a Path,
    pub(super) flags: &'a Capabilities,
    pub(super) interactive: bool,
    pub(super) progress: &'a Progress,
    pub(super) json: bool,
}

/// Confirm and commit one planned release.
pub(super) fn install_release(plan: &mut CatalogPlan, ctx: CommitContext<'_>) -> Result<()> {
    let CommitContext {
        selected,
        catalog,
        args,
        roots,
        cache,
        cache_use,
        state,
        game_id,
        installation,
        flags,
        interactive,
        progress,
        json,
    } = ctx;
    let reference = plan.selected.to_string();
    let mut report = io::stderr();
    let resolver = download::resolver(&args.nxm_links, !json && !progress.enabled(), &mut report);
    let mut prompter = install_consent::TerminalPrompter;
    let prepared = prepare_release_consent(
        plan,
        PrepareConsent::new(
            state.existing(),
            roots,
            flags,
            &args.allow_executable,
            interactive,
            cache,
            cache_use,
            download::transport(),
            &resolver,
            SourcePolicy::default(),
            progress.control(),
        ),
        &mut prompter,
        |reuse| {
            plan_data::plan(
                selected,
                catalog,
                state.existing(),
                game_id,
                installation,
                &args.file,
                cache,
                reuse,
                flags,
                &args.companions,
            )
        },
    )?;
    let mut store = state.open_writable(&ProtectedTarget {
        game: Some(game_id.to_owned()),
        root: Some(installation.to_path_buf()),
    })?;
    let outcome = commit_plan(CommitRequest::new(
        roots,
        cache,
        plan,
        &prepared.consent,
        download::transport(),
        &resolver,
        SourcePolicy::default(),
        CacheUse::Reuse,
        progress.control(),
        &mut store,
    ))?;
    let mut attempts = prepared.attempts;
    attempts.extend(outcome.attempts.iter().cloned());
    let package = outcome
        .packages
        .first()
        .context("the commit installed no package")?;
    print_release(
        &reference,
        package,
        outcome.operation_id.as_deref(),
        &attempts,
        json,
    )?;
    Ok(())
}

/// Confirm and commit every member of one stack plan.
pub(super) fn install_stack(plan: &mut CatalogPlan, ctx: CommitContext<'_>) -> Result<()> {
    let CommitContext {
        selected,
        catalog,
        args,
        roots,
        cache,
        cache_use,
        state,
        game_id,
        installation,
        flags,
        interactive,
        progress,
        json,
    } = ctx;
    let mut report = io::stderr();
    let resolver = download::resolver(&args.nxm_links, !json && !progress.enabled(), &mut report);
    let mut prompter = install_consent::TerminalPrompter;
    let prepared = prepare_stack_consent(
        plan,
        PrepareConsent::new(
            state.existing(),
            roots,
            flags,
            &args.allow_executable,
            interactive,
            cache,
            cache_use,
            download::transport(),
            &resolver,
            SourcePolicy::default(),
            progress.control(),
        ),
        &mut prompter,
        |reuse| {
            plan_data::plan(
                selected,
                catalog,
                state.existing(),
                game_id,
                installation,
                &args.file,
                cache,
                reuse,
                flags,
                &args.companions,
            )
        },
    )?;
    let mut store = state.open_writable(&ProtectedTarget {
        game: Some(game_id.to_owned()),
        root: Some(installation.to_path_buf()),
    })?;
    let outcome = commit_plan(CommitRequest::new(
        roots,
        cache,
        plan,
        &prepared.consent,
        download::transport(),
        &resolver,
        SourcePolicy::default(),
        CacheUse::Reuse,
        progress.control(),
        &mut store,
    ))?;
    let mut attempts = prepared.attempts;
    attempts.extend(outcome.attempts.iter().cloned());
    let members = plan.members()?;
    print_stack(&plan.selected, &members, &outcome, &attempts, json)?;
    Ok(())
}

/// Print one stack result, members in install order.
fn print_stack(
    selected: &CatalogReference,
    members: &[&modn_core::catalog_pipeline::PlannedRelease],
    outcome: &modn_core::catalog_pipeline::CommitOutcome,
    attempts: &[SourceAttempt],
    json: bool,
) -> Result<()> {
    let report: Vec<(String, &ManagedPackage)> = members
        .iter()
        .zip(&outcome.packages)
        .map(|(member, package)| (member.package.reference().to_string(), package))
        .collect();
    if json {
        let packages: Vec<_> = report
            .iter()
            .map(|(reference, package)| {
                serde_json::json!({"package": reference, "installed": package})
            })
            .collect();
        let mut result = serde_json::json!({
            "package": selected.to_string(),
            "stack": packages,
            "downloads": download::downloads_json(attempts),
        });
        if let Some(operation_id) = &outcome.operation_id {
            result["operation_id"] = serde_json::Value::String(operation_id.clone());
        }
        println!(
            "{}",
            serde_json::to_string_pretty(&result)
                .context("cannot serialize installation report")?
        );
    } else {
        for (reference, package) in &report {
            println!(
                "Installed {reference} ({} owned files)",
                package.files.len()
            );
        }
    }
    Ok(())
}

/// Print one release result.
fn print_release(
    reference: &str,
    package: &ManagedPackage,
    operation_id: Option<&str>,
    attempts: &[SourceAttempt],
    json: bool,
) -> Result<()> {
    if json {
        let mut result = serde_json::json!({
            "package": reference,
            "installed": package,
            "downloads": download::downloads_json(attempts),
        });
        if let Some(operation_id) = operation_id {
            result["operation_id"] = serde_json::Value::String(operation_id.to_owned());
        }
        println!("{}", serde_json::to_string_pretty(&result)?);
    } else {
        println!(
            "Installed {reference} ({} owned files)",
            package.files.len()
        );
    }
    Ok(())
}
