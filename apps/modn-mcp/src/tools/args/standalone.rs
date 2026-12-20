use super::validate::game_identifier;
use crate::config::Config;
use anyhow::{bail, Result};
use serde::Deserialize;
use serde_json::Value;
use std::ffi::OsString;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogSearch {
    query: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RegisteredGames {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListBuckets {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InspectArchive {
    archive: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct History {
    game_id: Option<String>,
}

pub(crate) fn catalog_search(_config: &Config, input: Value) -> Result<Vec<OsString>> {
    let search: CatalogSearch = serde_json::from_value(input)?;
    let mut args: Vec<OsString> = vec!["search".into()];
    if let Some(query) = search.query {
        if query.len() > 200 || query.starts_with('-') || query.chars().any(char::is_control) {
            bail!("invalid query");
        }
        args.push(query.into());
    }
    Ok(args)
}

pub(crate) fn registered_games(_config: &Config, input: Value) -> Result<Vec<OsString>> {
    let _: RegisteredGames = serde_json::from_value(input)?;
    Ok(vec!["game".into(), "list".into()])
}

pub(crate) fn list_buckets(_config: &Config, input: Value) -> Result<Vec<OsString>> {
    let _: ListBuckets = serde_json::from_value(input)?;
    Ok(vec!["bucket".into(), "list".into()])
}

pub(crate) fn inspect_archive(config: &Config, input: Value) -> Result<Vec<OsString>> {
    let archive: InspectArchive = serde_json::from_value(input)?;
    Ok(vec![
        "inspect".into(),
        config.input_path(&archive.archive, false)?.into_os_string(),
    ])
}

pub(crate) fn history(_config: &Config, input: Value) -> Result<Vec<OsString>> {
    let history: History = serde_json::from_value(input)?;
    let mut args: Vec<OsString> = Vec::new();
    if let Some(game) = history.game_id {
        game_identifier(&game)?;
        args.extend(["--game".into(), game.into()]);
    }
    args.push("history".into());
    Ok(args)
}
