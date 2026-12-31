use crate::state_access::{InstallationAccess, ManagerState};
use anyhow::{Context, Result};
use clap::{Args, ValueEnum};
use modn_core::buckets::{
    BrowseItem, BrowsePage, BrowseQuery, BrowseSort, BrowseState, BucketStore, BROWSE_PAGE_LIMIT,
};
use modn_core::manager_roots::ManagerRoots;
use modn_core::state::Store;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const PAGE_SIZE_LIMIT: i64 = BROWSE_PAGE_LIMIT as i64;

#[derive(Args)]
pub(super) struct BrowseArgs {
    /// Match mod ID or display name (omit to show all).
    query: Option<String>,

    /// Show only mods with this tag; repeat it to need several tags.
    #[arg(long = "tag", value_name = "TAG")]
    tags: Vec<String>,

    /// Show only mods in this state.
    #[arg(long, value_enum)]
    state: Option<StateArg>,

    /// Order of the mods; mods without the needed data come last.
    #[arg(long, value_enum, default_value_t = SortArg::Name)]
    sort: SortArg,

    /// Page to show, from 1.
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..))]
    page: u32,

    /// Mods on one page.
    #[arg(long, default_value_t = 30,
        value_parser = clap::value_parser!(u32).range(1..=PAGE_SIZE_LIMIT))]
    page_size: u32,

    /// Game installation directory.
    #[arg(long)]
    path: Option<PathBuf>,
}

#[derive(Clone, Copy, ValueEnum)]
enum StateArg {
    Installed,
    NotInstalled,
    UpdateAvailable,
}

#[derive(Clone, Copy, ValueEnum)]
enum SortArg {
    /// Display name.
    Name,
    /// The featured collection of the main bucket first.
    Featured,
    /// Newest upstream release first.
    Updated,
    /// Newest in the bucket first.
    New,
    /// Mods that most other mods need first.
    Required,
}

impl From<StateArg> for BrowseState {
    fn from(state: StateArg) -> Self {
        match state {
            StateArg::Installed => Self::Installed,
            StateArg::NotInstalled => Self::NotInstalled,
            StateArg::UpdateAvailable => Self::UpdateAvailable,
        }
    }
}

impl From<SortArg> for BrowseSort {
    fn from(sort: SortArg) -> Self {
        match sort {
            SortArg::Name => Self::Name,
            SortArg::Featured => Self::Featured,
            SortArg::Updated => Self::Updated,
            SortArg::New => Self::New,
            SortArg::Required => Self::Required,
        }
    }
}

pub(super) fn run(
    args: BrowseArgs,
    roots: &ManagerRoots,
    requested: Option<&str>,
    json: bool,
) -> Result<()> {
    let selected = ManagerState::load(roots)?
        .for_installation(roots, args.path, requested)?
        .open(InstallationAccess::ArchivePreview)?;
    let store = match selected.store {
        Some(store) => store,
        None => Store::open_empty_in_memory(roots.profile())?,
    };
    let game_id = selected.game_id;
    let packages = store.installed(&selected.root)?;
    let enabled = enabled_packages(&store, &selected.root)?;
    let mut query = BrowseQuery::default();
    query.text = args.query.unwrap_or_default();
    query.tags = args.tags;
    query.state = args.state.map(Into::into);
    query.sort = args.sort.into();
    query.page = usize::try_from(args.page).context("page number")?;
    query.page_size = usize::try_from(args.page_size).context("page size")?;
    let mut page = BucketStore::new(roots)
        .snapshot(Some(&game_id))?
        .browse(&game_id, &packages, &query);
    page.set_enabled_packages(&enabled);
    if json {
        println!("{}", serde_json::to_string_pretty(&page)?);
    } else {
        print_page(&page);
    }
    Ok(())
}

fn enabled_packages(store: &Store, game: &Path) -> Result<BTreeSet<String>> {
    Ok(modn_core::profiles::list(store, game)?
        .into_iter()
        .filter(|profile| profile.active)
        .flat_map(|profile| profile.packages)
        .filter(|package| package.enabled)
        .map(|package| package.package_id)
        .collect())
}

fn print_page(page: &BrowsePage) {
    if page.items.is_empty() {
        println!("No mods found.");
        return;
    }
    for item in &page.items {
        println!("{}", line(item));
    }
    println!(
        "Page {} of {}, {} found.",
        page.page, page.pages, page.total
    );
}

fn line(item: &BrowseItem) -> String {
    let mut line = match &item.release {
        Some(release) => format!(
            "{} ({}/{}/{}), version {}",
            item.name,
            release.bucket,
            release.package.game,
            release.package.id,
            release.package.version
        ),
        None => format!("{} (not in a bucket)", item.name),
    };
    if let Some(package) = &item.package {
        match &package.version {
            Some(version) => line.push_str(&format!(" [installed {version}]")),
            None => line.push_str(" [installed]"),
        }
        if !package.enabled {
            line.push_str(" [disabled]");
        }
    }
    if item.update_available {
        line.push_str(" [update available]");
    }
    line
}
