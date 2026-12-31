use super::{selected, with_path};
use crate::backend::Game;
use serde::Deserialize;
use std::ffi::OsString;

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum State {
    Installed,
    NotInstalled,
    UpdateAvailable,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Sort {
    Name,
    Featured,
    Updated,
    New,
    Required,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct BrowseFilters {
    text: String,
    tags: Vec<String>,
    state: Option<State>,
    sort: Sort,
    page: u32,
    page_size: u32,
}

impl State {
    fn name(self) -> &'static str {
        match self {
            Self::Installed => "installed",
            Self::NotInstalled => "not-installed",
            Self::UpdateAvailable => "update-available",
        }
    }
}

impl Sort {
    fn name(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Featured => "featured",
            Self::Updated => "updated",
            Self::New => "new",
            Self::Required => "required",
        }
    }
}

pub(crate) fn browse(game: &Game, filters: &BrowseFilters) -> Vec<OsString> {
    let mut args = selected(game);
    args.push("browse".into());
    args = with_path(args, &game.path);
    args.push(format!("--sort={}", filters.sort.name()).into());
    args.push(format!("--page={}", filters.page).into());
    args.push(format!("--page-size={}", filters.page_size).into());
    if let Some(state) = filters.state {
        args.push(format!("--state={}", state.name()).into());
    }
    for tag in &filters.tags {
        args.push(format!("--tag={tag}").into());
    }
    let text = filters.text.trim();
    if !text.is_empty() {
        args.push("--".into());
        args.push(text.into());
    }
    args
}
