//! `modn module discover`: the community catalogs that the official `main`
//! bucket names as game module sources.
//!
//! The command reads the installed `main` copy only. It never fetches,
//! registers or trusts a catalog; it prints the commands that do.

use anyhow::Result;
use modn_core::buckets::{BucketInfo, BucketStore, ModuleCatalog};
use modn_core::manager_roots::ManagerRoots;
use serde_json::json;

pub(super) fn run(roots: &ManagerRoots, game: Option<&str>, json_output: bool) -> Result<()> {
    let store = BucketStore::new(roots);
    let catalogs = store.module_catalogs(game)?;
    let registered = store.list()?;
    let official = store.official_games().unwrap_or_default();
    let entries: Vec<_> = catalogs
        .iter()
        .map(|catalog| entry(catalog, &registered, &official))
        .collect();
    if json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({ "catalogs": entries }))?
        );
        return Ok(());
    }
    if entries.is_empty() {
        match game {
            Some(game) => println!("main names no module catalog for {game}"),
            None => println!("main names no module catalogs"),
        }
        return Ok(());
    }
    for entry in &entries {
        print_entry(entry);
    }
    println!("Discovery trusts nothing. Check each fingerprint with the catalog author.");
    Ok(())
}

fn entry(
    catalog: &ModuleCatalog,
    registered: &[BucketInfo],
    official: &[String],
) -> serde_json::Value {
    let bucket = &catalog.bucket;
    let name = &bucket.name;
    let fingerprint = bucket.fingerprint.to_string();
    let info = registered.iter().find(|info| info.name == *name);
    let trusted = info.is_some_and(|info| info.module_trusted);
    let mut commands = Vec::new();
    if info.is_none() {
        commands.push(format!("modn bucket sync {name}"));
    }
    if !trusted {
        commands.push(format!(
            "modn bucket trust-modules {name} --fingerprint {fingerprint} --yes"
        ));
    }
    commands.push(format!("modn bucket sync {name}"));
    commands.dedup();
    let games: Vec<_> = catalog
        .games
        .iter()
        .map(|game| json!({ "id": game, "main_supplies": official.contains(game) }))
        .collect();
    json!({
        "name": name,
        "kind": bucket.kind.as_str(),
        "source": bucket.source,
        "revision": bucket.revision,
        "fingerprint": fingerprint,
        "description": bucket.description,
        "games": games,
        "registered": info.is_some(),
        "module_trusted": trusted,
        "commands": commands,
    })
}

fn print_entry(entry: &serde_json::Value) {
    let text = |key: &str| entry[key].as_str().unwrap_or_default().to_owned();
    let state = match (
        entry["registered"].as_bool(),
        entry["module_trusted"].as_bool(),
    ) {
        (_, Some(true)) => "trusted for modules",
        (Some(true), _) => "registered, not trusted for modules",
        _ => "not registered",
    };
    println!(
        "{}  {}  {}  ({state})",
        text("name"),
        text("fingerprint"),
        text("source")
    );
    println!("  {}", text("description"));
    for game in entry["games"].as_array().into_iter().flatten() {
        let id = game["id"].as_str().unwrap_or_default();
        if game["main_supplies"].as_bool() == Some(true) {
            println!("  module: {id} (main supplies {id}; the main module keeps priority)");
        } else {
            println!("  module: {id}");
        }
    }
    for command in entry["commands"].as_array().into_iter().flatten() {
        println!("  run: {}", command.as_str().unwrap_or_default());
    }
}
