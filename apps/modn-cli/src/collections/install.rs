//! `modn collection install`: the missing mods of a collection as one stack.

use super::resolve;
use crate::commands::InstallArgs;
use crate::progress::Progress;
use crate::selection::selected_installation;
use crate::state_access::ManagerState;
use anyhow::{bail, Result};
use modn_core::acquisition::ReleaseDigest;
use modn_core::buckets::{BucketPackage, BucketSnapshot, SuggestionAnswer, SuggestionAnswers};
use modn_core::error::{coded, ErrorCode};
use modn_core::manager_roots::ManagerRoots;
use modn_core::transactions::{CatalogDependency, DependencyState};
use std::path::PathBuf;

/// Install the missing mods of one collection as one stack: one
/// transaction, newest-first rollback and one undo. `skip` names the
/// collection mods that the user left out.
pub(super) fn run(
    mut args: InstallArgs,
    skip: &[String],
    catalog: &BucketSnapshot,
    roots: &ManagerRoots,
    json: bool,
    progress: &Progress,
) -> Result<()> {
    progress.begin()?;
    if args.download && !args.dry_run {
        bail!("--download only prepares a --dry-run; an install downloads what it needs");
    }
    if args.review.is_some() {
        bail!("--review applies only to standalone archives, not collections");
    }
    if args.fomod.is_some() {
        bail!("--fomod applies only to standalone archives, not collections");
    }
    let item = resolve(catalog, &args.target)?;
    let name = format!(
        "{}/{}/{}",
        item.bucket, item.collection.game, item.collection.id
    );
    if let Some(unknown) = skip.iter().find(|id| !item.collection.mods.contains(id)) {
        return Err(coded(
            ErrorCode::ModNotFound,
            format!("collection {name} does not list {unknown}"),
        ));
    }
    let (members, missing) = catalog.collection_members(item);
    let missing: Vec<_> = missing
        .into_iter()
        .filter(|id| !skip.contains(id))
        .collect();
    if !missing.is_empty() {
        return Err(coded(
            ErrorCode::ModNotFound,
            format!(
                "collection {name} names mods that its bucket does not publish: {}",
                missing.join(", ")
            ),
        ));
    }
    let chosen: Vec<_> = members
        .into_iter()
        .filter(|package| !skip.contains(&package.package.id))
        .collect();
    if chosen.is_empty() {
        bail!("--skip leaves no mod of collection {name} to install");
    }
    let absent = absent_members(&chosen, &item.collection.game, args.path.clone(), roots)?;
    let Some(selected) = last_root(&absent, catalog)? else {
        return Err(coded(
            ErrorCode::AlreadyInstalled,
            format!("every chosen mod of collection {name} is already installed"),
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
    )?;
    if item.suggests() && !args.dry_run {
        if let Err(error) = SuggestionAnswers::new(roots).record(
            &item.collection.game,
            &item.bucket,
            &item.collection.id,
            SuggestionAnswer::Installed,
        ) {
            eprintln!("warning: the install succeeded, but Modn could not remember it: {error:#}");
        }
    }
    Ok(())
}

/// Whether each member is installed in the selected installation, in member
/// order. Without manager state or a selected installation, none is.
pub(crate) fn installed_members(
    members: &[&BucketPackage],
    game: &str,
    path: Option<PathBuf>,
    roots: &ManagerRoots,
) -> Result<Vec<bool>> {
    let state = ManagerState::load_deferred(roots)?;
    let Some(store) = state.existing() else {
        return Ok(vec![false; members.len()]);
    };
    let Ok((_, installation)) = selected_installation(roots, Some(store), path, Some(game)) else {
        return Ok(vec![false; members.len()]);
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
    Ok(store
        .dependency_states(&installation, &required)?
        .into_iter()
        .map(|state| matches!(state, DependencyState::Ready { .. }))
        .collect())
}

fn absent_members<'a>(
    members: &[&'a BucketPackage],
    game: &str,
    path: Option<PathBuf>,
    roots: &ManagerRoots,
) -> Result<Vec<&'a BucketPackage>> {
    let installed = installed_members(members, game, path, roots)?;
    Ok(members
        .iter()
        .zip(installed)
        .filter(|(_, installed)| !installed)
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
