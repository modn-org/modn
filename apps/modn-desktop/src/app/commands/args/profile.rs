use super::{selected, with_path};
use crate::app::error::CommandError;
use crate::backend::Game;
use std::ffi::OsString;

fn command(game: &Game, words: &[&str]) -> Vec<OsString> {
    let mut args = selected(game);
    args.push("profile".into());
    args.extend(words.iter().map(OsString::from));
    with_path(args, &game.path)
}

fn checked(value: &str) -> Result<&str, CommandError> {
    if value.is_empty() || value.starts_with('-') {
        return Err(CommandError::invalid_id());
    }
    Ok(value)
}

pub(in crate::app::commands) fn profiles(game: &Game) -> Vec<OsString> {
    command(game, &["list"])
}

pub(in crate::app::commands) fn create_profile(
    game: &Game,
    name: &str,
    copy_of: Option<&str>,
) -> Result<Vec<OsString>, CommandError> {
    let name = checked(name)?;
    Ok(match copy_of {
        Some(source) => command(game, &["create", name, "--clone", checked(source)?]),
        None => command(game, &["create", name]),
    })
}

pub(in crate::app::commands) fn delete_profile(
    game: &Game,
    name: &str,
) -> Result<Vec<OsString>, CommandError> {
    Ok(command(game, &["delete", checked(name)?, "--yes"]))
}

pub(in crate::app::commands) fn plan_profile_switch(
    game: &Game,
    name: &str,
) -> Result<Vec<OsString>, CommandError> {
    Ok(command(game, &["switch", checked(name)?, "--dry-run"]))
}

pub(in crate::app::commands) fn switch_profile(
    game: &Game,
    name: &str,
) -> Result<Vec<OsString>, CommandError> {
    Ok(command(game, &["switch", checked(name)?, "--yes"]))
}

pub(in crate::app::commands) fn set_enabled(
    game: &Game,
    package_id: &str,
    enabled: bool,
) -> Result<Vec<OsString>, CommandError> {
    let change = if enabled { "enable" } else { "disable" };
    Ok(command(game, &[change, checked(package_id)?, "--yes"]))
}
