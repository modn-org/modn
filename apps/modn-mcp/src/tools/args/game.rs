use super::validate::{catalog_selector, game_identifier, operation_id, profile_name};
use crate::config::{identifier, Config};
use anyhow::Result;
use serde::Deserialize;
use serde_json::Value;
use std::ffi::OsString;

pub(super) struct GameArgs {
    pub(super) args: Vec<OsString>,
    path: OsString,
    pub(super) flags: Vec<OsString>,
}

impl GameArgs {
    pub(super) fn new(config: &Config, game_id: &str, game_path: &str) -> Result<Self> {
        game_identifier(game_id)?;
        let path = config.input_path(game_path, true)?.into_os_string();
        Ok(Self {
            args: vec!["--game".into(), game_id.into()],
            path,
            flags: Vec::new(),
        })
    }

    pub(super) fn finish(mut self, flag: Option<&str>) -> Vec<OsString> {
        self.args.extend(["--path".into(), self.path]);
        self.args.extend(self.flags);
        if let Some(flag) = flag {
            self.args.push(flag.into());
        }
        self.args
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PreviewInstall {
    game_path: String,
    game_id: String,
    archive: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PreviewUninstall {
    game_path: String,
    game_id: String,
    package: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PreviewCatalogInstall {
    game_path: String,
    game_id: String,
    #[serde(rename = "mod")]
    selector: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PreviewUndo {
    game_path: String,
    game_id: String,
    operation: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Doctor {
    game_path: String,
    game_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scan {
    game_path: String,
    game_id: String,
    #[serde(rename = "match")]
    matches: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListPackages {
    game_path: String,
    game_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileList {
    game_path: String,
    game_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Conflicts {
    game_path: String,
    game_id: String,
    profile: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PreviewProfileSwitch {
    game_path: String,
    game_id: String,
    profile: String,
}

pub(crate) fn preview_install(config: &Config, input: Value) -> Result<Vec<OsString>> {
    let input: PreviewInstall = serde_json::from_value(input)?;
    let mut game = GameArgs::new(config, &input.game_id, &input.game_path)?;
    let archive = config.input_path(&input.archive, false)?;
    game.args
        .extend(["install".into(), archive.into_os_string()]);
    Ok(game.finish(Some("--dry-run")))
}

pub(crate) fn preview_uninstall(config: &Config, input: Value) -> Result<Vec<OsString>> {
    let input: PreviewUninstall = serde_json::from_value(input)?;
    let mut game = GameArgs::new(config, &input.game_id, &input.game_path)?;
    identifier(&input.package)?;
    game.args.extend(["uninstall".into(), input.package.into()]);
    Ok(game.finish(Some("--dry-run")))
}

pub(crate) fn preview_catalog_install(config: &Config, input: Value) -> Result<Vec<OsString>> {
    let input: PreviewCatalogInstall = serde_json::from_value(input)?;
    let mut game = GameArgs::new(config, &input.game_id, &input.game_path)?;
    catalog_selector(config, &input.selector, &input.game_id)?;
    game.args.extend(["install".into(), input.selector.into()]);
    Ok(game.finish(Some("--dry-run")))
}

pub(crate) fn preview_undo(config: &Config, input: Value) -> Result<Vec<OsString>> {
    let input: PreviewUndo = serde_json::from_value(input)?;
    let mut game = GameArgs::new(config, &input.game_id, &input.game_path)?;
    game.args.push("undo".into());
    if let Some(operation) = input.operation {
        operation_id(&operation)?;
        game.args.push(operation.into());
    }
    Ok(game.finish(Some("--dry-run")))
}

pub(crate) fn doctor(config: &Config, input: Value) -> Result<Vec<OsString>> {
    let input: Doctor = serde_json::from_value(input)?;
    let mut game = GameArgs::new(config, &input.game_id, &input.game_path)?;
    game.args.push("doctor".into());
    Ok(game.finish(None))
}

pub(crate) fn scan(config: &Config, input: Value) -> Result<Vec<OsString>> {
    let input: Scan = serde_json::from_value(input)?;
    let mut game = GameArgs::new(config, &input.game_id, &input.game_path)?;
    game.args.push("scan".into());
    let matches = input.matches.unwrap_or_default();
    if matches.len() > 8 {
        anyhow::bail!("scan matches at most eight archives");
    }
    for archive in matches {
        let path = config.input_path(&archive, false)?;
        game.flags.extend(["--match".into(), path.into_os_string()]);
    }
    Ok(game.finish(None))
}

pub(crate) fn list_packages(config: &Config, input: Value) -> Result<Vec<OsString>> {
    let input: ListPackages = serde_json::from_value(input)?;
    let mut game = GameArgs::new(config, &input.game_id, &input.game_path)?;
    game.args.push("list".into());
    Ok(game.finish(None))
}

pub(crate) fn profile_list(config: &Config, input: Value) -> Result<Vec<OsString>> {
    let input: ProfileList = serde_json::from_value(input)?;
    let mut game = GameArgs::new(config, &input.game_id, &input.game_path)?;
    game.args.extend(["profile".into(), "list".into()]);
    Ok(game.finish(None))
}

pub(crate) fn conflicts(config: &Config, input: Value) -> Result<Vec<OsString>> {
    let input: Conflicts = serde_json::from_value(input)?;
    let mut game = GameArgs::new(config, &input.game_id, &input.game_path)?;
    game.args.push("conflicts".into());
    if let Some(profile) = input.profile {
        game.flags
            .extend(["--profile".into(), profile_name(&profile)?.into()]);
    }
    Ok(game.finish(None))
}

pub(crate) fn preview_profile_switch(config: &Config, input: Value) -> Result<Vec<OsString>> {
    let input: PreviewProfileSwitch = serde_json::from_value(input)?;
    let mut game = GameArgs::new(config, &input.game_id, &input.game_path)?;
    game.args.extend([
        "profile".into(),
        "switch".into(),
        profile_name(&input.profile)?.into(),
    ]);
    Ok(game.finish(Some("--dry-run")))
}
