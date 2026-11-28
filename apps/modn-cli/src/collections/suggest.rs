//! `modn collection suggest` and `decline`: the collection that Modn offers
//! once on a game's first install, and the remembered answer.

use super::install::installed_members;
use super::{details, resolve};
use crate::selection::selected_installation;
use crate::state_access::ManagerState;
use anyhow::{bail, Result};
use modn_core::buckets::{BucketSnapshot, SuggestionAnswer, SuggestionAnswers};
use modn_core::error::{coded, ErrorCode};
use modn_core::manager_roots::ManagerRoots;
use serde_json::{json, Value};
use std::path::PathBuf;

/// Print the suggestion for the selected game, or `null`. Modn suggests a
/// `main` collection only while the installation has no managed package and
/// no answer is remembered for the game.
pub(super) fn suggest(
    path: Option<PathBuf>,
    game: Option<&str>,
    catalog: &BucketSnapshot,
    roots: &ManagerRoots,
    json: bool,
) -> Result<()> {
    let Some(game) = game else {
        bail!("collection suggest needs --game");
    };
    let value = suggestion(path, game, catalog, roots)?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({ "suggestion": value }))?
        );
    } else if value.is_null() {
        println!("No suggestion.");
    } else {
        println!(
            "{} - {}",
            value["name"].as_str().unwrap_or_default(),
            value["summary"].as_str().unwrap_or_default()
        );
        for member in value["mods"].as_array().into_iter().flatten() {
            let mark = if member["installed"] == true {
                " (installed)"
            } else {
                ""
            };
            println!("  {}{mark}", member["id"].as_str().unwrap_or_default());
        }
    }
    Ok(())
}

fn suggestion(
    path: Option<PathBuf>,
    game: &str,
    catalog: &BucketSnapshot,
    roots: &ManagerRoots,
) -> Result<Value> {
    let Some(item) = catalog.suggested(game) else {
        return Ok(Value::Null);
    };
    if SuggestionAnswers::new(roots).answer(game)?.is_some() {
        return Ok(Value::Null);
    }
    let state = ManagerState::load_deferred(roots)?;
    if let Some(store) = state.existing() {
        if let Ok((_, installation)) =
            selected_installation(roots, Some(store), path.clone(), Some(game))
        {
            if !store.installed(&installation)?.is_empty() {
                return Ok(Value::Null);
            }
        }
    }
    let (members, _) = catalog.collection_members(item);
    let installed = installed_members(&members, game, path, roots)?;
    let mut value = details(catalog, item);
    for (member, installed) in value["mods"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .zip(installed)
    {
        member["installed"] = json!(installed);
    }
    Ok(value)
}

/// Remember that the user declined the suggested collection `target`.
pub(super) fn decline(
    target: &str,
    catalog: &BucketSnapshot,
    roots: &ManagerRoots,
    json: bool,
) -> Result<()> {
    let item = resolve(catalog, target)?;
    if !item.suggests() {
        return Err(coded(
            ErrorCode::CollectionNotFound,
            format!(
                "Modn does not suggest collection {}/{}/{}",
                item.bucket, item.collection.game, item.collection.id
            ),
        ));
    }
    SuggestionAnswers::new(roots).record(
        &item.collection.game,
        &item.bucket,
        &item.collection.id,
        SuggestionAnswer::Declined,
    )?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "declined": true,
                "bucket": item.bucket,
                "game": item.collection.game,
                "id": item.collection.id,
            }))?
        );
    } else {
        println!("Modn will not suggest {} again.", item.collection.name);
    }
    Ok(())
}
