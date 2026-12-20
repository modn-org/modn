use super::game::GameArgs;
use super::validate::{catalog_selector, operation_id, profile_name};
use crate::config::{identifier, Config};
use anyhow::{bail, Result};
use serde::Deserialize;
use serde_json::Value;
use std::ffi::OsString;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InstallArchive {
    game_path: String,
    game_id: String,
    archive: String,
    review: Option<String>,
    #[serde(rename = "approved")]
    _approved: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InstallCatalog {
    game_path: String,
    game_id: String,
    #[serde(rename = "mod")]
    selector: String,
    #[serde(rename = "approved")]
    _approved: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UninstallPackage {
    game_path: String,
    game_id: String,
    package: String,
    #[serde(rename = "approved")]
    _approved: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UndoOperation {
    game_path: String,
    game_id: String,
    operation: Option<String>,
    #[serde(rename = "approved")]
    _approved: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SwitchProfile {
    game_path: String,
    game_id: String,
    profile: String,
    #[serde(rename = "approved")]
    _approved: bool,
}

pub(crate) fn install_archive(config: &Config, input: Value) -> Result<Vec<OsString>> {
    let input: InstallArchive = serde_json::from_value(input)?;
    let mut game = GameArgs::new(config, &input.game_id, &input.game_path)?;
    let archive = config.input_path(&input.archive, false)?;
    game.args
        .extend(["install".into(), archive.into_os_string()]);
    if let Some(review) = input.review {
        if review.is_empty()
            || review.len() > 128
            || !review.bytes().all(|c| c.is_ascii_alphanumeric())
        {
            bail!("review must be the plan's review identity");
        }
        game.flags.extend(["--review".into(), review.into()]);
    }
    Ok(game.finish(Some("--yes")))
}

pub(crate) fn install_catalog(config: &Config, input: Value) -> Result<Vec<OsString>> {
    let input: InstallCatalog = serde_json::from_value(input)?;
    let mut game = GameArgs::new(config, &input.game_id, &input.game_path)?;
    catalog_selector(config, &input.selector, &input.game_id)?;
    game.args.extend(["install".into(), input.selector.into()]);
    Ok(game.finish(Some("--yes")))
}

pub(crate) fn uninstall_package(config: &Config, input: Value) -> Result<Vec<OsString>> {
    let input: UninstallPackage = serde_json::from_value(input)?;
    let mut game = GameArgs::new(config, &input.game_id, &input.game_path)?;
    identifier(&input.package)?;
    game.args.extend(["uninstall".into(), input.package.into()]);
    Ok(game.finish(Some("--yes")))
}

pub(crate) fn undo_operation(config: &Config, input: Value) -> Result<Vec<OsString>> {
    let input: UndoOperation = serde_json::from_value(input)?;
    let mut game = GameArgs::new(config, &input.game_id, &input.game_path)?;
    game.args.push("undo".into());
    if let Some(operation) = input.operation {
        operation_id(&operation)?;
        game.args.push(operation.into());
    }
    Ok(game.finish(Some("--yes")))
}

pub(crate) fn switch_profile(config: &Config, input: Value) -> Result<Vec<OsString>> {
    let input: SwitchProfile = serde_json::from_value(input)?;
    let mut game = GameArgs::new(config, &input.game_id, &input.game_path)?;
    game.args.extend([
        "profile".into(),
        "switch".into(),
        profile_name(&input.profile)?.into(),
    ]);
    Ok(game.finish(Some("--yes")))
}
