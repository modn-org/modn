use super::release_identity::same_release;
use super::{BucketPackage, BucketSnapshot};
use crate::transactions::{CatalogReference, ManagedPackage, ProviderProvenance};
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Most mods on one page of [`BucketSnapshot::browse`].
pub const BROWSE_PAGE_LIMIT: usize = 100;

const FEATURED: &str = "featured";

/// Which mods of one game to show, in which order and which page of them.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct BrowseQuery {
    /// Part of the mod ID or display name, in any letter case.
    pub text: String,
    /// Tags that a mod must all have.
    pub tags: Vec<String>,
    /// The only state to show.
    pub state: Option<BrowseState>,
    /// Order of the mods.
    pub sort: BrowseSort,
    /// Page number from 1. A larger number than the last page shows the last page.
    pub page: usize,
    /// Mods on each page, from 1 to [`BROWSE_PAGE_LIMIT`].
    pub page_size: usize,
}

impl Default for BrowseQuery {
    fn default() -> Self {
        Self {
            text: String::new(),
            tags: Vec::new(),
            state: None,
            sort: BrowseSort::Name,
            page: 1,
            page_size: 30,
        }
    }
}

/// State of a mod in one game installation.
#[expect(missing_docs, reason = "Variant names state their meaning")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum BrowseState {
    Installed,
    NotInstalled,
    UpdateAvailable,
}

/// Order of the mods. Mods without the needed data come last, by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum BrowseSort {
    /// Display name.
    Name,
    /// The `featured` collection of the `main` bucket first, in its order.
    Featured,
    /// Newest `released_on` first.
    Updated,
    /// Newest `listed_on` first.
    New,
    /// Mods that most other mods of the bucket depend on first.
    Required,
}

/// One page of mods, with the counts for the filters around it.
#[derive(Clone, Debug, Serialize)]
#[non_exhaustive]
pub struct BrowsePage {
    /// The mods of this page.
    pub items: Vec<BrowseItem>,
    /// Number of mods on all pages.
    pub total: usize,
    /// Number of this page, from 1.
    pub page: usize,
    /// Number of the last page, at least 1.
    pub pages: usize,
    /// For each tag, how many of the found mods have it.
    pub tags: Vec<BrowseTag>,
    /// How many mods each state would show with the same text and tags.
    pub states: BrowseCounts,
    /// The orders that this catalog has data for.
    pub sorts: Vec<BrowseSort>,
    /// Counts for the game without any filter.
    pub game: BrowseCounts,
    /// Every unpinned package with another release in its bucket.
    pub updates: Vec<BrowseUpdate>,
}

/// A mod of the catalog, an installed package, or both.
#[derive(Clone, Debug, Serialize)]
#[non_exhaustive]
pub struct BrowseItem {
    /// Display name. Without a catalog release it is the name on the online
    /// site, the mod ID or the package ID.
    pub name: String,
    /// The current release, when a bucket has the mod.
    pub release: Option<BucketPackage>,
    /// The installed package.
    pub package: Option<BrowsePackage>,
    /// True when `modn update` would change the package.
    pub update_available: bool,
    /// Number of other mods in the bucket that depend on this mod.
    pub required_by: usize,
    /// True when the `featured` collection of the `main` bucket has this mod.
    pub featured: bool,
}

/// The parts of an installed package that a list shows.
#[expect(missing_docs, reason = "Serialized names state their meaning")]
#[derive(Clone, Debug, Serialize)]
#[non_exhaustive]
pub struct BrowsePackage {
    pub id: String,
    pub mod_id: Option<String>,
    pub version: Option<String>,
    pub pinned: bool,
    /// False when the active profile does not use this package. It is true
    /// until [`BrowsePage::set_enabled_packages`] names the used packages.
    pub enabled: bool,
    pub catalog: Option<CatalogReference>,
    pub provider: Option<ProviderProvenance>,
}

/// One tag and the number of found mods that have it.
#[expect(missing_docs, reason = "Serialized names state their meaning")]
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct BrowseTag {
    pub name: String,
    pub count: usize,
}

/// Number of mods in each state.
#[expect(missing_docs, reason = "Serialized names state their meaning")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct BrowseCounts {
    pub all: usize,
    pub installed: usize,
    pub not_installed: usize,
    pub update_available: usize,
}

/// An installed package that an update of every mod changes.
#[expect(missing_docs, reason = "Serialized names state their meaning")]
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct BrowseUpdate {
    pub package_id: String,
    pub name: String,
}

impl BrowsePage {
    /// Marks each package that is not in `enabled` as disabled.
    pub fn set_enabled_packages(&mut self, enabled: &BTreeSet<String>) {
        for package in self.items.iter_mut().filter_map(|i| i.package.as_mut()) {
            package.enabled = enabled.contains(&package.id);
        }
    }
}

impl BrowseItem {
    fn has_state(&self, state: BrowseState) -> bool {
        match state {
            BrowseState::Installed => self.package.is_some(),
            BrowseState::NotInstalled => self.package.is_none(),
            BrowseState::UpdateAvailable => self.update_available,
        }
    }

    fn tags(&self) -> &[String] {
        self.release
            .as_ref()
            .map_or(&[], |release| &release.package.tags)
    }

    fn matches_text(&self, needle: &str) -> bool {
        let id = self.release.as_ref().map(|release| &release.package.id);
        self.name.to_lowercase().contains(needle)
            || id.is_some_and(|id| id.to_lowercase().contains(needle))
    }

    fn released_on(&self) -> Option<&str> {
        self.release.as_ref()?.package.released_on.as_deref()
    }

    fn listed_on(&self) -> Option<&str> {
        self.release.as_ref()?.package.listed_on.as_deref()
    }
}

impl BrowseCounts {
    fn of<'a>(items: impl Iterator<Item = &'a BrowseItem>) -> Self {
        let mut counts = Self::default();
        for item in items {
            counts.all += 1;
            counts.installed += usize::from(item.has_state(BrowseState::Installed));
            counts.not_installed += usize::from(item.has_state(BrowseState::NotInstalled));
            counts.update_available += usize::from(item.has_state(BrowseState::UpdateAvailable));
        }
        counts
    }
}

impl BucketSnapshot {
    /// One page of the current releases of `game`, joined with the packages of
    /// one installation. A package without a current release is an own mod.
    #[must_use]
    pub fn browse(
        &self,
        game: &str,
        installed: &[ManagedPackage],
        query: &BrowseQuery,
    ) -> BrowsePage {
        let featured = self.featured_ranks(game);
        let mut items = self.joined(game, installed);
        for item in &mut items {
            item.featured = featured_rank(item, &featured).is_some();
        }
        let sorts = available_sorts(&items, &featured);
        let game_counts = BrowseCounts::of(items.iter());
        let updates = updates(&items);

        let needle = query.text.trim().to_lowercase();
        items.retain(|item| {
            item.matches_text(&needle) && query.tags.iter().all(|tag| item.tags().contains(tag))
        });
        let states = BrowseCounts::of(items.iter());
        items.retain(|item| query.state.is_none_or(|state| item.has_state(state)));
        sort(&mut items, query.sort, &featured);

        let total = items.len();
        let size = query.page_size.clamp(1, BROWSE_PAGE_LIMIT);
        let pages = total.div_ceil(size).max(1);
        let page = query.page.clamp(1, pages);
        BrowsePage {
            tags: tag_counts(&items),
            items: items
                .into_iter()
                .skip((page - 1) * size)
                .take(size)
                .collect(),
            total,
            page,
            pages,
            states,
            sorts,
            game: game_counts,
            updates,
        }
    }

    fn joined(&self, game: &str, installed: &[ManagedPackage]) -> Vec<BrowseItem> {
        let releases = || {
            self.packages()
                .iter()
                .filter(|release| release.package.game == game)
        };
        let mut required: HashMap<(&str, &str), usize> = HashMap::new();
        for release in releases() {
            let named: BTreeSet<&str> = release
                .package
                .dependencies
                .iter()
                .map(String::as_str)
                .filter(|id| *id != release.package.id)
                .collect();
            for id in named {
                *required.entry((&release.bucket, id)).or_default() += 1;
            }
        }
        let mut free: Vec<&ManagedPackage> = installed.iter().collect();
        let mut items: Vec<BrowseItem> = releases()
            .map(|release| {
                let reference = release.reference();
                let package = free
                    .iter()
                    .position(|package| package.catalog.as_ref() == Some(&reference))
                    .map(|index| free.remove(index));
                BrowseItem {
                    name: release.package.name.clone(),
                    update_available: package
                        .is_some_and(|package| !same_release(package, &release.package)),
                    package: package.map(BrowsePackage::from),
                    required_by: required
                        .get(&(release.bucket.as_str(), release.package.id.as_str()))
                        .copied()
                        .unwrap_or(0),
                    release: Some(release.clone()),
                    featured: false,
                }
            })
            .collect();
        items.extend(free.into_iter().map(|package| {
            BrowseItem {
                name: package
                    .catalog
                    .as_ref()
                    .map(|catalog| catalog.mod_id.clone())
                    .or_else(|| Some(package.provider.as_ref()?.package.clone()))
                    .or_else(|| package.mod_id.clone())
                    .unwrap_or_else(|| package.id.clone()),
                release: None,
                package: Some(package.into()),
                update_available: false,
                required_by: 0,
                featured: false,
            }
        }));
        items
    }

    fn featured_ranks(&self, game: &str) -> HashMap<&str, usize> {
        self.collections()
            .iter()
            .find(|item| {
                item.bucket == "main"
                    && item.collection.game == game
                    && item.collection.id == FEATURED
            })
            .map(|item| item.collection.mods.iter().map(String::as_str).zip(0..))
            .into_iter()
            .flatten()
            .collect()
    }
}

impl From<&ManagedPackage> for BrowsePackage {
    fn from(package: &ManagedPackage) -> Self {
        Self {
            id: package.id.clone(),
            mod_id: package.mod_id.clone(),
            version: package.version.clone(),
            pinned: package.pinned,
            enabled: true,
            catalog: package.catalog.clone(),
            provider: package.provider.clone(),
        }
    }
}

fn featured_rank(item: &BrowseItem, featured: &HashMap<&str, usize>) -> Option<usize> {
    let release = item.release.as_ref()?;
    (release.bucket == "main")
        .then(|| featured.get(release.package.id.as_str()).copied())
        .flatten()
}

fn available_sorts(items: &[BrowseItem], featured: &HashMap<&str, usize>) -> Vec<BrowseSort> {
    let any = |has_data: &dyn Fn(&BrowseItem) -> bool| items.iter().any(has_data);
    [
        (BrowseSort::Name, true),
        (
            BrowseSort::Featured,
            any(&|item| featured_rank(item, featured).is_some()),
        ),
        (
            BrowseSort::Updated,
            any(&|item| item.released_on().is_some()),
        ),
        (BrowseSort::New, any(&|item| item.listed_on().is_some())),
        (BrowseSort::Required, any(&|item| item.required_by > 0)),
    ]
    .into_iter()
    .filter_map(|(sort, available)| available.then_some(sort))
    .collect()
}

fn sort(items: &mut [BrowseItem], sort: BrowseSort, featured: &HashMap<&str, usize>) {
    items.sort_by_cached_key(|item| {
        let bucket = item.release.as_ref().map(|release| release.bucket.clone());
        (item.name.to_lowercase(), bucket)
    });
    match sort {
        BrowseSort::Name => {}
        BrowseSort::Featured => {
            items.sort_by_key(|item| featured_rank(item, featured).unwrap_or(usize::MAX));
        }
        BrowseSort::Updated => items.sort_by(|a, b| b.released_on().cmp(&a.released_on())),
        BrowseSort::New => items.sort_by(|a, b| b.listed_on().cmp(&a.listed_on())),
        BrowseSort::Required => items.sort_by_key(|item| Reverse(item.required_by)),
    }
}

fn tag_counts(items: &[BrowseItem]) -> Vec<BrowseTag> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for tag in items.iter().flat_map(BrowseItem::tags) {
        *counts.entry(tag).or_default() += 1;
    }
    counts
        .into_iter()
        .map(|(name, count)| BrowseTag {
            name: name.to_owned(),
            count,
        })
        .collect()
}

fn updates(items: &[BrowseItem]) -> Vec<BrowseUpdate> {
    let mut updates: Vec<BrowseUpdate> = items
        .iter()
        .filter(|item| item.update_available)
        .filter_map(|item| Some((item, item.package.as_ref()?)))
        .filter(|(_, package)| !package.pinned)
        .map(|(item, package)| BrowseUpdate {
            package_id: package.id.clone(),
            name: item.name.clone(),
        })
        .collect();
    updates.sort_by_cached_key(|update| update.name.to_lowercase());
    updates
}

#[cfg(test)]
mod tests;
