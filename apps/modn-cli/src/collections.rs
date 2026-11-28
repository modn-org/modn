//! `modn collection`: list and show the curated mod lists of the buckets.

use anyhow::Result;
use clap::Subcommand;
use modn_core::buckets::{BucketCollection, BucketSnapshot, BucketStore};
use modn_core::error::{coded, ErrorCode};
use modn_core::manager_roots::ManagerRoots;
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
}

pub(super) fn run(
    command: &CollectionCommand,
    roots: &ManagerRoots,
    game: Option<&str>,
    json: bool,
) -> Result<()> {
    let catalog = BucketStore::new(roots).snapshot(game)?;
    match command {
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
            let item = resolve(&catalog, target)?;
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
