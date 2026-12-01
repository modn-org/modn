//! `modn module discover`: the community catalogs that the official `main`
//! bucket names as game module sources.
//!
//! The command reads the installed `main` copy only. It never fetches,
//! registers or trusts a catalog; it prints the commands that do.

use anyhow::{Context, Result};
use modn_core::buckets::{BucketInfo, BucketStore, CatalogHost, KnownBucket, ModuleCatalog};
use modn_core::manager_roots::ManagerRoots;
use serde_json::{json, Value};

pub(super) fn run(roots: &ManagerRoots, game: Option<&str>, json_output: bool) -> Result<()> {
    let store = BucketStore::new(roots);
    let catalogs = store.module_catalogs(game)?;
    let registered = store.list()?;
    let official = store
        .official_games()
        .context("cannot list the games that the local main bucket supplies")?;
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

fn entry(catalog: &ModuleCatalog, registered: &[BucketInfo], official: &[String]) -> Value {
    let bucket = &catalog.bucket;
    let name = &bucket.name;
    let fingerprint = bucket.fingerprint.to_string();
    let info = registered.iter().find(|info| info.name == *name);
    let mismatch = info.and_then(|info| mismatch(bucket, info));
    let mismatched = mismatch.is_some();
    // `module_trusted` is true only when the stored trust record names the
    // bucket's pinned signer, so this also requires main's signer to be the
    // one trusted for modules.
    let trusted = !mismatched && info.is_some_and(|info| info.module_trusted);
    let commands = commands(name, info.is_some(), mismatched, trusted, &fingerprint);
    let games: Vec<_> = catalog
        .games
        .iter()
        .map(|game| json!({ "id": game, "main_supplies": official.contains(game) }))
        .collect();
    let mut entry = json!({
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
    });
    if let Some(mismatch) = mismatch {
        entry["mismatch"] = json!(mismatch);
    }
    entry
}

/// The commands that register, trust and sync the catalog that `main` names.
///
/// A registration that does not match `main` gets no sync command: syncing
/// would overwrite a bucket the user registered for another source.
fn commands(
    name: &str,
    registered: bool,
    mismatched: bool,
    trusted: bool,
    fingerprint: &str,
) -> Vec<String> {
    if mismatched {
        return vec![
            "modn bucket list".to_owned(),
            format!("modn bucket remove {name}"),
        ];
    }
    let mut commands = Vec::new();
    if !registered {
        commands.push(format!("modn bucket sync {name}"));
    }
    if !trusted {
        commands.push(format!(
            "modn bucket trust-modules {name} --fingerprint {fingerprint} --yes"
        ));
    }
    commands.push(format!("modn bucket sync {name}"));
    commands.dedup();
    commands
}

/// Explain why an existing registration does not name the catalog that `main`
/// lists under the same name, or return `None` when source and signer agree.
fn mismatch(bucket: &KnownBucket, info: &BucketInfo) -> Option<String> {
    let expected_signer = bucket.fingerprint.to_string();
    let mut conflicts = Vec::new();
    match info.primary.as_ref() {
        Some(primary) => {
            if primary.kind_name() != bucket.kind.as_str() || host_source(primary) != bucket.source
            {
                conflicts.push(format!(
                    "main names {} {}, the registration uses {}",
                    bucket.kind.as_str(),
                    bucket.source,
                    primary.label()
                ));
            }
        }
        None => conflicts.push(format!(
            "main names {} {}, the registration is a local folder",
            bucket.kind.as_str(),
            bucket.source
        )),
    }
    let signer = info.signer_key_id.as_deref();
    if !signer.is_some_and(|signer| signer.eq_ignore_ascii_case(&expected_signer)) {
        conflicts.push(format!(
            "main names signer {expected_signer}, the registration pins {}",
            signer.unwrap_or("no signer")
        ));
    }
    if conflicts.is_empty() {
        return None;
    }
    Some(format!(
        "registered bucket {} does not match the catalog that main names: {}. Inspect it with `modn bucket list`, then remove it with `modn bucket remove {}` or use another name before syncing main's catalog.",
        bucket.name,
        conflicts.join("; "),
        bucket.name
    ))
}

/// The source URL of one registered catalog host.
fn host_source(host: &CatalogHost) -> String {
    if let Some(git) = host.git_source() {
        return git.remote;
    }
    if let Some(zip) = host.zip_source() {
        return zip.url;
    }
    String::new()
}

fn print_entry(entry: &Value) {
    let text = |key: &str| entry[key].as_str().unwrap_or_default().to_owned();
    let state = if entry["mismatch"].is_string() {
        "registered for a different source or signer"
    } else {
        match (
            entry["registered"].as_bool(),
            entry["module_trusted"].as_bool(),
        ) {
            (_, Some(true)) => "trusted for modules",
            (Some(true), _) => "registered, not trusted for modules",
            _ => "not registered",
        }
    };
    println!(
        "{}  {}  {}  ({state})",
        text("name"),
        text("fingerprint"),
        text("source")
    );
    println!("  {}", text("description"));
    if let Some(mismatch) = entry["mismatch"].as_str() {
        println!("  mismatch: {mismatch}");
    }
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
