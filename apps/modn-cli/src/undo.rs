use crate::commands::UndoArgs;
use crate::progress::Progress;
use crate::selection::selected_installation;
use crate::state_access::{ManagerState, ProtectedTarget};
use anyhow::{bail, Context, Result};
use modn_core::deploy::{DeployChangeAction, DeployFileChange, DeployUndoPlan};
use modn_core::error::{coded, ErrorCode};
use modn_core::history::{HistoryContext, HistoryKind, HistoryOperation};
use modn_core::manager_roots::ManagerRoots;
use modn_core::state::Store;
use modn_core::transactions::{ManagedPackage, ProviderMember};
use modn_core::undo::{conflict, inverse};
use std::path::PathBuf;

mod restore;

use restore::{current_package, restores, RestoreCheck};

fn deploy_files(target: &HistoryOperation) -> usize {
    target
        .packages
        .first()
        .map_or(0, |package| package.files.len())
}

fn action_label(action: DeployChangeAction) -> &'static str {
    match action {
        DeployChangeAction::Created => "create",
        DeployChangeAction::Replaced => "replace",
        DeployChangeAction::Deleted => "delete",
    }
}

fn print_plan(target: &HistoryOperation, json: bool, dry_run: bool) -> Result<()> {
    let packages: Vec<&str> = target
        .packages
        .iter()
        .map(|package| package.mod_id.as_str())
        .collect();
    if json {
        let mut report = serde_json::json!({
            "undo": target.id,
            "kind": inverse(target.kind).as_str(),
            "packages": packages,
        });
        if target.kind == HistoryKind::Deploy {
            report["files"] = serde_json::json!(deploy_files(target));
        }
        if dry_run {
            report["dry_run"] = serde_json::Value::Bool(true);
        }
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else if target.kind == HistoryKind::Deploy {
        println!(
            "Would undo {} (deploy) by restoring {} generated file(s).",
            target.id,
            deploy_files(target)
        );
    } else {
        println!(
            "Would undo {} ({}) by {}: {}",
            target.id,
            target.kind.as_str(),
            if target.kind == HistoryKind::Install {
                "removing packages"
            } else {
                "installing packages"
            },
            packages.join(", ")
        );
    }
    Ok(())
}

fn print_deploy_plan(plan: &DeployUndoPlan, json: bool) -> Result<()> {
    if json {
        let mut report = serde_json::to_value(plan)?;
        report["undo"] = serde_json::json!(plan.target_id);
        report["kind"] = serde_json::json!("deploy");
        report["dry_run"] = serde_json::Value::Bool(true);
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }
    println!(
        "Would undo {} (deploy) by restoring {} path(s):",
        plan.target_id,
        plan.changes.len()
    );
    for change in &plan.changes {
        println!("  {} {}", action_label(change.action), change.path);
    }
    Ok(())
}

fn named_installation<'a>(
    store: &Store,
    operations: &'a [HistoryOperation],
    args: &UndoArgs,
    requested: Option<&str>,
) -> Result<Option<(PathBuf, &'a str)>> {
    let named = operations.iter().find(|operation| {
        args.path.is_none()
            && args.id.as_ref() == Some(&operation.id)
            && requested.is_none_or(|game| game == operation.game_id)
    });
    let Some(operation) = named else {
        return Ok(None);
    };
    let registered = store
        .list()?
        .iter()
        .any(|entry| entry.game_id == operation.game_id && entry.path == operation.installation);
    Ok(registered.then(|| (operation.installation.clone(), operation.game_id.as_str())))
}

pub(super) fn run(
    args: &UndoArgs,
    roots: &ManagerRoots,
    requested: Option<&str>,
    json: bool,
    progress: &Progress,
) -> Result<()> {
    progress.begin()?;
    let state = ManagerState::load(roots)?
        .require_existing("no manager state database; there is no operation to undo")?;
    let read = state
        .existing()
        .context("existing manager state is readable")?;
    let operations = read.history(None)?;
    let (path, requested) = match named_installation(read, &operations, args, requested)? {
        Some((path, game)) => (Some(path), Some(game)),
        None => (args.path.clone(), requested),
    };
    let (game_id, installation) = selected_installation(roots, Some(read), path, requested)?;
    let belongs = |operation: &HistoryOperation| {
        operation.game_id == game_id && operation.installation == installation
    };
    let target = match args.id.as_deref() {
        Some(id) => match operations.iter().find(|operation| operation.id == id) {
            Some(operation) if belongs(operation) => Some(operation.clone()),
            Some(operation) => {
                return Err(coded(
                    ErrorCode::UndoNotFound,
                    format!(
                        "operation {id} belongs to {} at {}, not to {game_id} at {}",
                        operation.game_id,
                        operation.installation.display(),
                        installation.display()
                    ),
                ));
            }
            None => None,
        },
        None => operations
            .iter()
            .find(|operation| belongs(operation))
            .cloned(),
    }
    .ok_or_else(|| {
        coded(
            ErrorCode::UndoNotFound,
            args.id.as_deref().map_or_else(
                || {
                    format!(
                        "no committed operation to undo for {game_id} at {}",
                        installation.display()
                    )
                },
                |id| {
                    format!(
                        "no committed operation {id} for {game_id} at {}",
                        installation.display()
                    )
                },
            ),
        )
    })?;
    if let Some(found) = conflict(&operations, &target) {
        return Err(coded(
            ErrorCode::UndoConflict,
            format!(
                "operation {} ({}) {}; undo it first",
                found.operation_id,
                found.kind.as_str(),
                found.reason
            ),
        ));
    }
    let restore = target.kind != HistoryKind::Install;
    if restore && progress.enabled() && !args.yes && !args.dry_run {
        return Err(coded(
            ErrorCode::ApprovalRequired,
            "undo writes game files; pass --yes with --progress json",
        ));
    }
    if args.dry_run {
        if target.kind == HistoryKind::Deploy {
            let plan = read.preview_undo_deploy(&target)?;
            print_deploy_plan(&plan, json)?;
            if !json {
                println!("No game file or manager record changes.");
            }
            return Ok(());
        }
        let plan = if restore {
            restores(read, roots, &target, args, progress, RestoreCheck::Here)?
        } else {
            Vec::new()
        };
        print_plan(&target, json, true)?;
        if !json {
            for path in plan.iter().flat_map(|restore| &restore.plan.kept_settings) {
                println!("  keeps your {path}");
            }
        }
        if !json && !plan.is_empty() {
            println!("Archives verified; no game file or manager record changes.");
        }
        return Ok(());
    }
    if !args.yes {
        print_plan(&target, json, false)?;
        return Err(coded(
            ErrorCode::InvalidArguments,
            "undo changes game files; rerun with --yes",
        ));
    }
    let mut store = state.open_writable(&ProtectedTarget {
        game: Some(target.game_id.clone()),
        root: Some(target.installation.clone()),
    })?;
    store.set_control(progress.control().clone());
    store.set_history_context(
        HistoryContext::new(target.game_id.clone(), target.installation.clone())
            .with_undo_of(target.id.clone()),
    );
    let mut removed = Vec::new();
    let mut installed: Vec<ManagedPackage> = Vec::new();
    let mut changed: Vec<DeployFileChange> = Vec::new();
    match target.kind {
        HistoryKind::Install => {
            removed = store.uninstall_for_undo(&target.installation, &target)?;
        }
        HistoryKind::Update => {
            let mut restored =
                restores(&store, roots, &target, args, progress, RestoreCheck::InCore)?;
            for (package, restore) in target.packages.iter().zip(restored.drain(..)) {
                let current = current_package(&store, &target, package)?;
                if let Some(install) = restore.provider {
                    installed.push(store.update_provider_package(
                        &target.installation,
                        &current.id,
                        &ProviderMember::new(
                            restore.archive,
                            install,
                            restore.approved_executables,
                        ),
                        restore.policy,
                        Some(&restore.expected),
                        |_| Ok(restore.plan),
                    )?);
                    continue;
                }
                let release = restore
                    .release
                    .as_ref()
                    .context("history record has no catalog release to restore")?;
                let source = package
                    .release_before
                    .as_ref()
                    .and_then(|release| release.source.as_ref())
                    .context("history record has no release source")?;
                store.set_history_context(
                    HistoryContext::new(target.game_id.clone(), target.installation.clone())
                        .with_undo_of(target.id.clone())
                        .with_source(&release.reference, source.clone()),
                );
                installed.push(store.update_catalog_release_checked(
                    &target.installation,
                    &current.id,
                    &restore.archive,
                    &restore.plan,
                    release,
                    restore.policy,
                    &restore.approved_executables,
                    &restore.expected,
                )?);
            }
        }
        HistoryKind::Uninstall => {
            let archives = restores(&store, roots, &target, args, progress, RestoreCheck::InCore)?;
            installed = store.restore_for_undo(&target.installation, &target, &archives)?;
        }
        HistoryKind::Deploy => {
            changed = store.undo_deploy(&target)?;
        }
        _ => bail!("unknown history kind"),
    }
    let effect = inverse(target.kind);
    let operation_id = store.committed_operation_id().map(str::to_owned);
    if json {
        let mut result = if target.kind == HistoryKind::Deploy {
            serde_json::json!({
                "undo": target.id,
                "kind": effect.as_str(),
                "changed": changed,
            })
        } else {
            serde_json::json!({
                "undo": target.id,
                "kind": effect.as_str(),
                "removed": removed,
                "installed": installed.iter().map(|package| package.id.clone()).collect::<Vec<_>>(),
            })
        };
        if let Some(operation_id) = operation_id {
            result["operation_id"] = serde_json::Value::String(operation_id);
        }
        println!("{}", serde_json::to_string_pretty(&result)?);
    } else if target.kind == HistoryKind::Deploy {
        println!(
            "Undid {} by restoring {} generated file(s).",
            target.id,
            changed.len()
        );
    } else if removed.is_empty() {
        println!(
            "Undid {} by installing {} package(s).",
            target.id,
            installed.len()
        );
    } else {
        println!("Undid {} by removing {}.", target.id, removed.join(", "));
    }
    Ok(())
}
