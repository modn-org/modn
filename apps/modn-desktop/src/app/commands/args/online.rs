use super::{THUMBNAIL_BATCH_LIMIT, checked_id, with_executables, with_native_injector, with_path};
use crate::app::error::CommandError;
use crate::backend::Game;
use serde::Deserialize;
use std::ffi::OsString;

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Sort {
    Updated,
    Newest,
    Downloads,
    Rating,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct OnlineSearch {
    text: String,
    categories: Vec<String>,
    sort: Sort,
    page: u32,
    deprecated: bool,
    adult: bool,
}

impl Sort {
    fn name(self) -> &'static str {
        match self {
            Self::Updated => "updated",
            Self::Newest => "newest",
            Self::Downloads => "downloads",
            Self::Rating => "rating",
        }
    }
}

fn online(game_id: &str, command: &str) -> Result<Vec<OsString>, CommandError> {
    Ok(vec![
        "--game".into(),
        checked_id(game_id)?.into(),
        "online".into(),
        command.into(),
    ])
}

pub(crate) fn source(game_id: &str) -> Result<Vec<OsString>, CommandError> {
    online(game_id, "source")
}

pub(crate) fn categories(game_id: &str) -> Result<Vec<OsString>, CommandError> {
    online(game_id, "categories")
}

pub(crate) fn search(game_id: &str, search: &OnlineSearch) -> Result<Vec<OsString>, CommandError> {
    let mut args = online(game_id, "search")?;
    args.push(format!("--sort={}", search.sort.name()).into());
    args.push(format!("--page={}", search.page).into());
    for id in &search.categories {
        args.push(format!("--category={id}").into());
    }
    if search.deprecated {
        args.push("--deprecated".into());
    }
    if search.adult {
        args.push("--adult".into());
    }
    let text = search.text.trim();
    if !text.is_empty() {
        args.push("--".into());
        args.push(text.into());
    }
    Ok(args)
}

pub(crate) fn show(game_id: &str, package: &str) -> Result<Vec<OsString>, CommandError> {
    let mut args = online(game_id, "show")?;
    args.extend(["--".into(), package.into()]);
    Ok(args)
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum OnlineChange {
    Install,
    Update,
}

fn change(
    game: &Game,
    change: OnlineChange,
    package: &str,
    allow_native_injector: bool,
    allow_executables: &[String],
    mode: &[&str],
) -> Result<Vec<OsString>, CommandError> {
    let command = match change {
        OnlineChange::Install => "install",
        OnlineChange::Update => "update",
    };
    let args = with_path(online(&game.game_id, command)?, &game.path);
    let args = with_native_injector(args, allow_native_injector);
    let mut args = with_executables(args, allow_executables)?;
    args.extend(mode.iter().map(OsString::from));
    args.extend(["--".into(), package.into()]);
    Ok(args)
}

pub(crate) fn review(
    game: &Game,
    kind: OnlineChange,
    package: &str,
    allow_executables: &[String],
) -> Result<Vec<OsString>, CommandError> {
    let mode = ["--dry-run", "--download"];
    change(game, kind, package, false, allow_executables, &mode)
}

pub(crate) fn commit(
    game: &Game,
    kind: OnlineChange,
    package: &str,
    allow_native_injector: bool,
    allow_executables: &[String],
    review_identity: &str,
) -> Result<Vec<OsString>, CommandError> {
    let review = format!("--review={review_identity}");
    let mode = ["--yes", review.as_str()];
    change(
        game,
        kind,
        package,
        allow_native_injector,
        allow_executables,
        &mode,
    )
}

pub(crate) fn images(game_id: &str, urls: &[String]) -> Result<Vec<OsString>, CommandError> {
    if urls.is_empty() || urls.len() > THUMBNAIL_BATCH_LIMIT {
        return Err(CommandError::new("INVALID_ARGUMENTS"));
    }
    let mut args = online(game_id, "images")?;
    args.push("--".into());
    args.extend(urls.iter().map(OsString::from));
    Ok(args)
}
