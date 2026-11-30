//! Map one validated tool call to literal CLI arguments.

use super::WRITE_TOOLS;
use crate::config::{identifier, Config};
use anyhow::{anyhow, bail, Result};
use serde::Deserialize;
use serde_json::Value;
use std::ffi::OsString;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    query: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Archive {
    archive: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct History {
    game_id: Option<String>,
}

/// The inputs of every tool that acts on one game installation. Each tool
/// takes only its own optional fields; `accepts` refuses the others.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GameCall {
    game_path: String,
    game_id: String,
    archive: Option<String>,
    package: Option<String>,
    #[serde(rename = "mod")]
    selector: Option<String>,
    operation: Option<String>,
    review: Option<String>,
    #[serde(rename = "match")]
    archives: Option<Vec<String>>,
    profile: Option<String>,
    #[serde(default)]
    approved: bool,
}

impl GameCall {
    fn accepts(&self, name: &str) -> Result<()> {
        let allowed: &[&str] = match name {
            "preview_install" => &["archive"],
            "install_archive" => &["archive", "review"],
            "preview_uninstall" | "uninstall_package" => &["package"],
            "preview_catalog_install" | "install_catalog" => &["mod"],
            "preview_undo" | "undo_operation" => &["operation"],
            "scan" => &["match"],
            "conflicts" | "preview_profile_switch" | "switch_profile" => &["profile"],
            _ => &[],
        };
        let present = [
            ("archive", self.archive.is_some()),
            ("package", self.package.is_some()),
            ("mod", self.selector.is_some()),
            ("operation", self.operation.is_some()),
            ("review", self.review.is_some()),
            ("match", self.archives.is_some()),
            ("profile", self.profile.is_some()),
        ];
        if let Some((field, _)) = present
            .iter()
            .find(|(field, present)| *present && !allowed.contains(field))
        {
            bail!("{name} does not accept {field}");
        }
        Ok(())
    }
}

fn required(value: Option<String>, field: &str) -> Result<String> {
    value.ok_or_else(|| anyhow!("missing {field}"))
}

pub fn arguments(config: &Config, name: &str, input: Value) -> Result<Vec<OsString>> {
    if !input.is_object() {
        bail!("tool arguments must be an object");
    }
    let write = WRITE_TOOLS.contains(&name);
    if !write && input.get("approved").is_some() {
        bail!("preview does not accept approval");
    }
    let mut args: Vec<OsString> = Vec::new();
    match name {
        "catalog_search" => {
            let search: Search = serde_json::from_value(input)?;
            args.push("search".into());
            if let Some(query) = search.query {
                if query.len() > 200
                    || query.starts_with('-')
                    || query.chars().any(char::is_control)
                {
                    bail!("invalid query");
                }
                args.push(query.into());
            }
        }
        "registered_games" => {
            let _: Empty = serde_json::from_value(input)?;
            args.extend(["game".into(), "list".into()]);
        }
        "list_buckets" => {
            let _: Empty = serde_json::from_value(input)?;
            args.extend(["bucket".into(), "list".into()]);
        }
        "inspect_archive" => {
            let archive: Archive = serde_json::from_value(input)?;
            args.extend([
                "inspect".into(),
                config.input_path(&archive.archive, false)?.into_os_string(),
            ]);
        }
        "history" => {
            let history: History = serde_json::from_value(input)?;
            if let Some(game) = history.game_id {
                game_identifier(&game)?;
                args.extend(["--game".into(), game.into()]);
            }
            args.push("history".into());
        }
        _ if super::known(name, true) => {
            return game_arguments(config, name, write, serde_json::from_value(input)?);
        }
        _ => bail!("unknown tool"),
    }
    Ok(args)
}

fn game_arguments(
    config: &Config,
    name: &str,
    write: bool,
    call: GameCall,
) -> Result<Vec<OsString>> {
    call.accepts(name)?;
    if write && !(config.allow_writes && call.approved) {
        bail!("write requires server opt-in and approved=true");
    }
    game_identifier(&call.game_id)?;
    let game = config.input_path(&call.game_path, true)?;
    let mut args: Vec<OsString> = vec!["--game".into(), call.game_id.clone().into()];
    let mut flags: Vec<OsString> = Vec::new();
    match name {
        "preview_install" | "install_archive" => {
            let archive = config.input_path(&required(call.archive, "archive")?, false)?;
            args.extend(["install".into(), archive.into_os_string()]);
            if let Some(review) = call.review {
                if review.is_empty()
                    || review.len() > 128
                    || !review.bytes().all(|c| c.is_ascii_alphanumeric())
                {
                    bail!("review must be the plan's review identity");
                }
                flags.extend(["--review".into(), review.into()]);
            }
        }
        "preview_uninstall" | "uninstall_package" => {
            let package = required(call.package, "package")?;
            identifier(&package)?;
            args.extend(["uninstall".into(), package.into()]);
        }
        "preview_catalog_install" | "install_catalog" => {
            let selector = required(call.selector, "mod")?;
            catalog_selector(config, &selector, &call.game_id)?;
            args.extend(["install".into(), selector.into()]);
        }
        "preview_undo" | "undo_operation" => {
            args.push("undo".into());
            if let Some(operation) = call.operation {
                identifier(&operation)?;
                if operation.contains('/') {
                    bail!("operation must be one history ID");
                }
                args.push(operation.into());
            }
        }
        "doctor" => args.push("doctor".into()),
        "profile_list" => args.extend(["profile".into(), "list".into()]),
        "conflicts" => {
            args.push("conflicts".into());
            if let Some(profile) = call.profile {
                flags.extend(["--profile".into(), profile_name(&profile)?.into()]);
            }
        }
        "preview_profile_switch" | "switch_profile" => {
            let profile = required(call.profile, "profile")?;
            args.extend([
                "profile".into(),
                "switch".into(),
                profile_name(&profile)?.into(),
            ]);
        }
        "list_packages" => args.push("list".into()),
        "scan" => {
            args.push("scan".into());
            let archives = call.archives.unwrap_or_default();
            if archives.len() > 8 {
                bail!("scan matches at most eight archives");
            }
            for archive in archives {
                flags.extend([
                    "--match".into(),
                    config.input_path(&archive, false)?.into_os_string(),
                ]);
            }
        }
        _ => bail!("unknown tool"),
    }
    args.extend(["--path".into(), game.into_os_string()]);
    args.extend(flags);
    if !matches!(
        name,
        "doctor" | "list_packages" | "scan" | "profile_list" | "conflicts"
    ) {
        args.push(if write { "--yes" } else { "--dry-run" }.into());
    }
    Ok(args)
}

/// A profile name is one identifier segment; it never becomes a flag or a path.
fn profile_name(value: &str) -> Result<&str> {
    identifier(value)?;
    if value.contains(['/', '.']) {
        bail!("profile must be a single profile name");
    }
    Ok(value)
}

fn game_identifier(value: &str) -> Result<()> {
    identifier(value)?;
    if value.contains(['/', '.']) {
        bail!("game_id must be a single identifier");
    }
    Ok(())
}

/// Accept only `bucket/game/mod` for `game` from `main` or an allowed bucket.
fn catalog_selector(config: &Config, selector: &str, game: &str) -> Result<()> {
    identifier(selector)?;
    let parts: Vec<&str> = selector.split('/').collect();
    let [bucket, selector_game, mod_id] = parts[..] else {
        bail!("mod must be a qualified bucket/game/mod selector");
    };
    if selector_game != game || mod_id.is_empty() || mod_id.contains('.') {
        bail!("mod must name a package of game_id");
    }
    if !config.bucket_allowed(bucket) {
        bail!(
            "bucket {bucket} is not allowed; the operator names community buckets with --allow-bucket"
        );
    }
    Ok(())
}
