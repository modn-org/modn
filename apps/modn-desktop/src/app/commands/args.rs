use crate::app::error::CommandError;
use crate::backend::Game;
use serde::Deserialize;
use serde_json::Value;
use std::ffi::OsString;
use std::path::Path;

#[derive(Deserialize)]
struct CatalogTarget {
    bucket: String,
    game_id: String,
    mod_id: String,
}

#[derive(Deserialize)]
struct InstalledPackage {
    id: String,
    #[serde(default)]
    catalog: Option<CatalogTarget>,
}

fn catalog_target(packages: &Value, package_id: &str) -> Result<String, CommandError> {
    let packages: Vec<InstalledPackage> = serde_json::from_value(packages.clone())
        .map_err(|error| CommandError::from(anyhow::Error::from(error)))?;
    let package = packages
        .into_iter()
        .find(|package| package.id == package_id)
        .ok_or_else(CommandError::package_not_found)?;
    let catalog = package
        .catalog
        .ok_or_else(CommandError::update_not_in_catalog)?;
    if catalog.bucket.is_empty() || catalog.game_id.is_empty() || catalog.mod_id.is_empty() {
        return Err(CommandError::update_not_in_catalog());
    }
    Ok(format!(
        "{}/{}/{}",
        catalog.bucket, catalog.game_id, catalog.mod_id
    ))
}

pub(super) fn selected(game: &Game) -> Vec<OsString> {
    vec!["--game".into(), game.game_id.clone().into()]
}

pub(super) fn with_path(mut args: Vec<OsString>, path: &Path) -> Vec<OsString> {
    args.push("--path".into());
    args.push(path.as_os_str().to_os_string());
    args
}

fn with_native_injector(mut args: Vec<OsString>, allowed: bool) -> Vec<OsString> {
    if allowed {
        args.push("--allow-native-injector".into());
    }
    args
}

fn with_executables(
    mut args: Vec<OsString>,
    executables: &[String],
) -> Result<Vec<OsString>, CommandError> {
    for executable in executables {
        if !game_relative(executable) {
            return Err(CommandError::invalid_executable());
        }
        args.push("--allow-executable".into());
        args.push(executable.into());
    }
    Ok(args)
}

pub(super) fn game_relative(executable: &str) -> bool {
    let bytes = executable.as_bytes();
    let drive_prefix = bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    !executable.is_empty()
        && !executable.starts_with('-')
        && !executable.starts_with('/')
        && !executable.starts_with('\\')
        && !drive_prefix
        && executable
            .split(['/', '\\'])
            .all(|component| component != "..")
}

pub(super) fn list_games() -> Vec<OsString> {
    vec!["game".into(), "list".into()]
}

pub(super) fn list_packages(game: &Game) -> Vec<OsString> {
    let mut args = selected(game);
    args.push("list".into());
    with_path(args, &game.path)
}

pub(super) fn catalog(game_id: &str, query: Option<&str>) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec!["--game".into(), game_id.into(), "search".into()];
    if let Some(query) = query {
        args.push(query.into());
    }
    args
}

pub(super) fn install_archive_dry_run(
    game: &Game,
    archive: &Path,
    allow_native_injector: bool,
    executables: &[String],
) -> Result<Vec<OsString>, CommandError> {
    let mut args = selected(game);
    args.push("install".into());
    args.push(archive.as_os_str().to_os_string());
    args.push("--dry-run".into());
    let args = with_native_injector(with_path(args, &game.path), allow_native_injector);
    with_executables(args, executables)
}

pub(super) fn install_archive_commit(
    game: &Game,
    archive: &Path,
    allow_native_injector: bool,
    executables: &[String],
) -> Result<Vec<OsString>, CommandError> {
    let mut args = selected(game);
    args.push("install".into());
    args.push(archive.as_os_str().to_os_string());
    args.push("--yes".into());
    let args = with_native_injector(with_path(args, &game.path), allow_native_injector);
    with_executables(args, executables)
}

pub(super) fn install_mod_commit(
    game: &Game,
    mod_id: &str,
    allow_native_injector: bool,
    executables: &[String],
) -> Result<Vec<OsString>, CommandError> {
    let mut args = selected(game);
    args.push("install".into());
    args.push(mod_id.into());
    args.push("--yes".into());
    let args = with_native_injector(with_path(args, &game.path), allow_native_injector);
    with_executables(args, executables)
}

pub(super) fn nxm_direct_dry_run(
    game: &Game,
    link: &str,
    allow_native_injector: bool,
    executables: &[String],
) -> Result<Vec<OsString>, CommandError> {
    let mut args = selected(game);
    args.push("install".into());
    args.push(link.into());
    args.push("--dry-run".into());
    args.push("--download".into());
    let args = with_native_injector(with_path(args, &game.path), allow_native_injector);
    with_executables(args, executables)
}

pub(super) fn nxm_direct_commit(
    game: &Game,
    link: &str,
    allow_native_injector: bool,
    executables: &[String],
    review_identity: &str,
) -> Result<Vec<OsString>, CommandError> {
    let mut args = selected(game);
    args.push("install".into());
    args.push(link.into());
    args.push("--yes".into());
    args.push("--review".into());
    args.push(review_identity.into());
    let args = with_native_injector(with_path(args, &game.path), allow_native_injector);
    with_executables(args, executables)
}

pub(super) fn cache_show(mod_id: u64) -> Vec<OsString> {
    vec!["cache".into(), "show".into(), mod_id.to_string().into()]
}

pub(super) fn plan_install(game: &Game, mod_id: &str) -> Vec<OsString> {
    let mut args = selected(game);
    args.push("install".into());
    args.push(mod_id.into());
    args.push("--dry-run".into());
    with_path(args, &game.path)
}

pub(super) fn media(game_id: &str, mod_id: &str) -> Result<Vec<OsString>, CommandError> {
    Ok(vec![
        "--game".into(),
        checked_id(game_id)?.into(),
        "media".into(),
        checked_id(mod_id)?.into(),
    ])
}

pub(super) fn pin(
    game: &Game,
    package_id: &str,
    pinned: bool,
) -> Result<Vec<OsString>, CommandError> {
    if package_id.is_empty() || package_id.starts_with('-') {
        return Err(CommandError::invalid_id());
    }
    let mut args = selected(game);
    args.push(if pinned { "pin" } else { "unpin" }.into());
    args.push(package_id.into());
    Ok(with_path(args, &game.path))
}

pub(super) fn recover(game_id: &str) -> Result<Vec<OsString>, CommandError> {
    Ok(vec![
        "--game".into(),
        checked_id(game_id)?.into(),
        "recover".into(),
        "--yes".into(),
    ])
}

fn collection_reference(
    game_id: &str,
    bucket: &str,
    collection: &str,
) -> Result<String, CommandError> {
    Ok(format!(
        "{}/{}/{}",
        checked_id(bucket)?,
        checked_id(game_id)?,
        checked_id(collection)?
    ))
}

pub(super) fn collection_suggest(game: &Game) -> Result<Vec<OsString>, CommandError> {
    let args = vec![
        "--game".into(),
        checked_id(&game.game_id)?.into(),
        "collection".into(),
        "suggest".into(),
    ];
    Ok(with_path(args, &game.path))
}

pub(super) fn collection_list(game_id: &str) -> Result<Vec<OsString>, CommandError> {
    Ok(vec![
        "collection".into(),
        "list".into(),
        "--game".into(),
        checked_id(game_id)?.into(),
    ])
}

pub(super) fn featured_collection(game_id: &str) -> Result<Vec<OsString>, CommandError> {
    let game_id = checked_id(game_id)?;
    Ok(vec![
        "--game".into(),
        game_id.into(),
        "collection".into(),
        "show".into(),
        format!("main/{game_id}/featured").into(),
    ])
}

pub(super) fn collection_decline(
    game_id: &str,
    bucket: &str,
    collection: &str,
) -> Result<Vec<OsString>, CommandError> {
    Ok(vec![
        "collection".into(),
        "decline".into(),
        collection_reference(game_id, bucket, collection)?.into(),
    ])
}

pub(super) fn collection_install(
    game: &Game,
    bucket: &str,
    collection: &str,
    skip: &[String],
    allow_native_injector: bool,
    executables: &[String],
) -> Result<Vec<OsString>, CommandError> {
    let mut args = selected(game);
    args.push("collection".into());
    args.push("install".into());
    args.push(collection_reference(&game.game_id, bucket, collection)?.into());
    args.push("--yes".into());
    let mut args = with_native_injector(with_path(args, &game.path), allow_native_injector);
    for id in skip {
        args.push("--skip".into());
        args.push(checked_id(id)?.into());
    }
    with_executables(args, executables)
}

pub(super) fn pack_import(
    game: &Game,
    pack: &Path,
    allow_native_injector: bool,
    executables: &[String],
) -> Result<Vec<OsString>, CommandError> {
    if !pack.is_absolute() {
        return Err(CommandError::invalid_id());
    }
    let mut args = selected(game);
    args.push("pack".into());
    args.push("import".into());
    args.push(pack.as_os_str().to_os_string());
    args.push("--yes".into());
    let args = with_native_injector(with_path(args, &game.path), allow_native_injector);
    with_executables(args, executables)
}

pub(super) fn uninstall(game: &Game, package_id: &str) -> Vec<OsString> {
    let mut args = selected(game);
    args.push("uninstall".into());
    args.push(package_id.into());
    args.push("--yes".into());
    with_path(args, &game.path)
}

pub(super) fn update(
    game: &Game,
    packages: &Value,
    package_id: &str,
    allow_native_injector: bool,
    executables: &[String],
) -> Result<Vec<OsString>, CommandError> {
    let target = catalog_target(packages, package_id)?;
    let mut args = selected(game);
    args.push("update".into());
    args.push(target.into());
    args.push("--yes".into());
    let args = with_native_injector(with_path(args, &game.path), allow_native_injector);
    with_executables(args, executables)
}

pub(super) fn undo(
    operation_id: &str,
    allow_native_injector: bool,
    executables: &[String],
) -> Result<Vec<OsString>, CommandError> {
    let args: Vec<OsString> = vec!["undo".into(), operation_id.into(), "--yes".into()];
    let args = with_native_injector(args, allow_native_injector);
    with_executables(args, executables)
}

pub(super) fn history(game_id: &str) -> Vec<OsString> {
    vec!["--game".into(), game_id.into(), "history".into()]
}

pub(super) fn detect_games() -> Vec<OsString> {
    vec!["game".into(), "detect".into()]
}

pub(super) fn game_add(game_id: &str, path: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec!["game".into(), "add".into(), game_id.into()];
    args = with_path(args, path);
    args
}

pub(super) fn game_remove(game_id: &str, path: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec!["game".into(), "remove".into(), game_id.into()];
    args = with_path(args, path);
    args
}

pub(super) fn play(game_id: &str, path: &Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec!["play".into(), game_id.into()];
    args = with_path(args, path);
    args
}

pub(super) fn diagnostics() -> Vec<OsString> {
    vec!["doctor".into()]
}

pub(super) fn valid_id(value: &str) -> bool {
    value.len() <= 64
        && value.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        })
}

fn checked_id(value: &str) -> Result<&str, CommandError> {
    if valid_id(value) {
        Ok(value)
    } else {
        Err(CommandError::invalid_id())
    }
}

pub(super) fn theme_list(game: Option<&str>) -> Result<Vec<OsString>, CommandError> {
    let mut args: Vec<OsString> = vec!["theme".into(), "list".into()];
    if let Some(game) = game {
        args.push("--game".into());
        args.push(checked_id(game)?.into());
    }
    Ok(args)
}

pub(super) fn theme_resolve(game: &str) -> Result<Vec<OsString>, CommandError> {
    Ok(vec![
        "theme".into(),
        "resolve".into(),
        "--game".into(),
        checked_id(game)?.into(),
    ])
}

pub(super) fn theme_select(
    game: &str,
    theme: &str,
    variant: Option<&str>,
) -> Result<Vec<OsString>, CommandError> {
    let mut args: Vec<OsString> = vec![
        "theme".into(),
        "select".into(),
        checked_id(game)?.into(),
        checked_id(theme)?.into(),
    ];
    if let Some(variant) = variant {
        args.push("--variant".into());
        args.push(checked_id(variant)?.into());
    }
    Ok(args)
}

pub(super) fn theme_select_none(game: &str) -> Result<Vec<OsString>, CommandError> {
    Ok(vec![
        "theme".into(),
        "select".into(),
        checked_id(game)?.into(),
        "--none".into(),
    ])
}

pub(super) fn theme_reset(game: Option<&str>) -> Result<Vec<OsString>, CommandError> {
    let mut args: Vec<OsString> = vec!["theme".into(), "reset".into()];
    if let Some(game) = game {
        args.push("--game".into());
        args.push(checked_id(game)?.into());
    }
    Ok(args)
}

pub(super) fn theme_register(directory: &Path) -> Vec<OsString> {
    vec![
        "theme".into(),
        "register".into(),
        directory.as_os_str().to_os_string(),
    ]
}

#[cfg(test)]
#[path = "args/collection_tests.rs"]
mod collection_tests;
#[cfg(test)]
#[path = "args/tests.rs"]
mod tests;
#[cfg(test)]
#[path = "args/theme_tests.rs"]
mod theme_tests;
