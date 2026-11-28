//! `modn collection`: list and show the curated mod lists of the buckets.

use crate::commands::InstallArgs;
use crate::progress::Progress;
use crate::selection::selected_installation;
use crate::state_access::ManagerState;
use anyhow::Result;
use clap::Subcommand;
use modn_core::acquisition::ReleaseDigest;
use modn_core::buckets::{BucketCollection, BucketPackage, BucketSnapshot, BucketStore};
use modn_core::error::{coded, ErrorCode};
use modn_core::manager_roots::ManagerRoots;
use modn_core::transactions::{CatalogDependency, DependencyState};
use serde_json::{json, Value};

#[derive(Subcommand)]
pub(super) enum CollectionCommand {
    /// List the collections of every bucket, or of one game with --game.
    List,
    /// Show one collection and the current release of each of its mods.
    Show {
        /// Collection, game/collection or bucket/game/collection.
        target: String,
    },
    /// Install the missing mods of a collection in one transaction.
    Install(InstallArgs),
}

pub(super) fn run(
    command: CollectionCommand,
    roots: &ManagerRoots,
    game: Option<&str>,
    json: bool,
    progress: &Progress,
) -> Result<()> {
    let catalog = BucketStore::new(roots).snapshot(game)?;
    match command {
        CollectionCommand::Install(args) => return install(args, &catalog, roots, json, progress),
        CollectionCommand::List => {
            let list: Vec<Value> = catalog.collections().iter().map(summary).collect();
            if json {
                println!("{}", serde_json::to_string_pretty(&list)?);
            } else if list.is_empty() {
                println!("No collections.");
            } else {
                for item in catalog.collections() {
                    let collection = &item.collection;
                    let mark = if item.suggests() { " (suggested)" } else { "" };
                    println!(
                        "{}/{}/{}{mark} - {}",
                        item.bucket, collection.game, collection.id, collection.name
                    );
                }
            }
        }
        CollectionCommand::Show { target } => {
            let item = resolve(&catalog, &target)?;
            let value = details(&catalog, item);
            if json {
                println!("{}", serde_json::to_string_pretty(&value)?);
            } else {
                println!("{} - {}", item.collection.name, item.collection.summary);
                for member in value["mods"].as_array().into_iter().flatten() {
                    println!(
                        "  {} {}",
                        member["id"].as_str().unwrap_or_default(),
                        member["version"].as_str().unwrap_or_default()
                    );
                }
                for missing in value["missing"].as_array().into_iter().flatten() {
                    println!(
                        "  {} (not in the catalog)",
                        missing.as_str().unwrap_or_default()
                    );
                }
            }
        }
    }
    Ok(())
}

/// Install the missing mods of one collection as one stack: one
/// transaction, newest-first rollback and one undo.
fn install(
    mut args: InstallArgs,
    catalog: &BucketSnapshot,
    roots: &ManagerRoots,
    json: bool,
    progress: &Progress,
) -> Result<()> {
    progress.begin()?;
    if args.download && !args.dry_run {
        anyhow::bail!("--download only prepares a --dry-run; an install downloads what it needs");
    }
    if args.review.is_some() {
        anyhow::bail!("--review applies only to standalone archives, not collections");
    }
    let item = resolve(catalog, &args.target)?;
    let (members, missing) = catalog.collection_members(item);
    if !missing.is_empty() {
        return Err(coded(
            ErrorCode::ModNotFound,
            format!(
                "collection {}/{}/{} names mods that its bucket does not publish: {}",
                item.bucket,
                item.collection.game,
                item.collection.id,
                missing.join(", ")
            ),
        ));
    }
    let absent = absent_members(&members, &item.collection.game, &args, roots)?;
    let Some(selected) = last_root(&absent, catalog)? else {
        return Err(coded(
            ErrorCode::AlreadyInstalled,
            format!(
                "every mod of collection {}/{}/{} is already installed",
                item.bucket, item.collection.game, item.collection.id
            ),
        ));
    };
    args.companions = absent
        .iter()
        .filter(|package| package.package.id != selected.package.id)
        .map(|package| (*package).clone())
        .collect();
    crate::catalog_install::install_resolved(
        selected.clone(),
        catalog,
        &args,
        roots,
        json,
        progress,
    )
}

/// The collection members that the selected installation does not hold.
fn absent_members<'a>(
    members: &[&'a BucketPackage],
    game: &str,
    args: &InstallArgs,
    roots: &ManagerRoots,
) -> Result<Vec<&'a BucketPackage>> {
    let state = ManagerState::load_deferred(roots)?;
    let Some(store) = state.existing() else {
        return Ok(members.to_vec());
    };
    let Ok((_, installation)) =
        selected_installation(roots, Some(store), args.path.clone(), Some(game))
    else {
        return Ok(members.to_vec());
    };
    let required = members
        .iter()
        .map(|package| {
            Ok(CatalogDependency::with_digest(
                package.reference(),
                ReleaseDigest::from_pin(package.package.pin())?,
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    let states = store.dependency_states(&installation, &required)?;
    Ok(members
        .iter()
        .zip(states)
        .filter(|(_, state)| !matches!(state, DependencyState::Ready { .. }))
        .map(|(package, _)| *package)
        .collect())
}

/// The last member that no other member needs, so the stack can install it
/// last; `None` when no member is left.
fn last_root<'a>(
    members: &[&'a BucketPackage],
    catalog: &BucketSnapshot,
) -> Result<Option<&'a BucketPackage>> {
    for candidate in members.iter().rev() {
        let mut needed = false;
        for other in members {
            if other.package.id == candidate.package.id {
                continue;
            }
            let order = catalog.install_order(other)?;
            if order
                .iter()
                .any(|package| package.package.id == candidate.package.id)
            {
                needed = true;
                break;
            }
        }
        if !needed {
            return Ok(Some(candidate));
        }
    }
    Ok(members.last().copied())
}

/// The collection that `target` names, refused when none or several match.
pub(super) fn resolve<'a>(
    catalog: &'a BucketSnapshot,
    target: &str,
) -> Result<&'a BucketCollection> {
    let mut candidates = catalog.collection_candidates(target)?;
    match candidates.len() {
        0 => Err(coded(
            ErrorCode::CollectionNotFound,
            format!("catalog collection not found: {target}"),
        )),
        1 => Ok(candidates.remove(0)),
        _ => Err(coded(
            ErrorCode::AmbiguousTarget,
            format!(
                "ambiguous collection {target:?}; choose one of: {}",
                candidates
                    .iter()
                    .map(|item| format!(
                        "{}/{}/{}",
                        item.bucket, item.collection.game, item.collection.id
                    ))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        )),
    }
}

fn summary(item: &BucketCollection) -> Value {
    let collection = &item.collection;
    json!({
        "bucket": item.bucket,
        "game": collection.game,
        "id": collection.id,
        "name": collection.name,
        "summary": collection.summary,
        "mods": collection.mods,
        "suggested": item.suggests(),
    })
}

fn details(catalog: &BucketSnapshot, item: &BucketCollection) -> Value {
    let (members, missing) = catalog.collection_members(item);
    let mut value = summary(item);
    value["mods"] = members
        .iter()
        .map(|package| {
            json!({
                "id": package.package.id,
                "name": package.package.name,
                "version": package.package.version,
                "native_injector": package.package.native_injector,
            })
        })
        .collect();
    value["missing"] = json!(missing);
    value
}
