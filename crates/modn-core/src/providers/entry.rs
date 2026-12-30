use super::names::valid_segment;
use super::text::{block, line};
use super::transport::allowed;
use super::{invalid_answer, Provider, ProviderPackage, ProviderPackageVersion};
use crate::buckets::valid_date;
use anyhow::Result;
use serde::Serialize;

/// The most entries on one search page.
pub const ENTRY_LIMIT: usize = 50;
/// The most versions that a package page keeps, newest first.
pub const VERSION_LIMIT: usize = 200;
/// The most dependencies of one version.
pub const DEPENDENCY_LIMIT: usize = 256;

const NAME_LIMIT: usize = 120;
const SUMMARY_LIMIT: usize = 300;
const DESCRIPTION_LIMIT: usize = 16 * 1024;
const CATEGORY_LIMIT: usize = 40;
const CATEGORY_COUNT_LIMIT: usize = 16;
const CATEGORY_LIST_LIMIT: usize = 200;

/// The order of search results.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum SortOrder {
    /// The most recently updated first.
    #[default]
    Updated,
    /// The newest package first.
    Newest,
    /// The most downloads first.
    Downloads,
    /// The best rating first.
    Rating,
}

/// One search of one community.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct SearchQuery {
    /// The community of the game, from the game module.
    pub community: String,
    /// Free text. Empty text lists everything.
    pub text: String,
    /// Category ids of the provider. An entry has at least one of them.
    pub categories: Vec<String>,
    /// Also list packages that the author or provider advises against.
    pub deprecated: bool,
    /// Also list packages that the provider marks as adult content.
    pub adult: bool,
    /// The order of the results.
    pub sort: SortOrder,
    /// The page number. The first page is 1.
    pub page: u32,
}

impl SearchQuery {
    /// The first page of everything in `community`.
    #[must_use]
    pub fn new(community: &str) -> Self {
        Self {
            community: community.to_owned(),
            page: 1,
            ..Self::default()
        }
    }
}

/// One category that a search of a community can use.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct ProviderCategory {
    /// The id for [`SearchQuery::categories`].
    pub id: String,
    /// The name that a front end shows.
    pub name: String,
}

impl ProviderCategory {
    /// A category.
    #[must_use]
    pub fn new(id: String, name: String) -> Self {
        Self { id, name }
    }
}

pub(super) fn clean_categories(categories: &mut Vec<ProviderCategory>) {
    for category in &mut *categories {
        category.name = line(&category.name, CATEGORY_LIMIT);
    }
    categories.retain(|category| valid_segment(&category.id) && !category.name.is_empty());
    categories.truncate(CATEGORY_LIST_LIMIT);
}

/// One package in a listing. Its text comes from the provider's users.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct ProviderEntry {
    /// The package on the provider.
    pub package: ProviderPackage,
    /// The display name.
    pub name: String,
    /// The author or team.
    pub author: String,
    /// One line about the package.
    pub summary: String,
    /// The newest version, when the answer names it.
    pub version: Option<ProviderPackageVersion>,
    /// The package page on the provider.
    pub page_url: String,
    /// The image, for [`ProviderClient::image`](super::ProviderClient::image).
    pub image_url: Option<String>,
    /// Category names.
    pub categories: Vec<String>,
    /// Downloads, when the provider counts them.
    pub downloads: Option<u64>,
    /// Rating score, when the provider has one.
    pub rating: Option<u64>,
    /// Day of the last update, as `YYYY-MM-DD`.
    pub updated_on: Option<String>,
    /// True when the author or provider advises against the package.
    pub deprecated: bool,
    /// True when the provider marks adult content.
    pub adult: bool,
}

impl ProviderEntry {
    /// An entry with only the fields that every provider has.
    #[must_use]
    pub fn new(package: ProviderPackage, name: String, author: String, page_url: String) -> Self {
        Self {
            package,
            name,
            author,
            summary: String::new(),
            version: None,
            page_url,
            image_url: None,
            categories: Vec::new(),
            downloads: None,
            rating: None,
            updated_on: None,
            deprecated: false,
            adult: false,
        }
    }

    pub(super) fn clean(&mut self, provider: &dyn Provider) -> Result<()> {
        if !allowed(&self.page_url, provider.hosts()) {
            return Err(invalid_answer(
                provider.name(),
                &format!("the page of {} is on another host", self.package),
            ));
        }
        self.image_url = self
            .image_url
            .take()
            .filter(|url| allowed(url, provider.hosts()));
        self.name = line(&self.name, NAME_LIMIT);
        if self.name.is_empty() {
            self.name = self.package.as_str().to_owned();
        }
        self.author = line(&self.author, NAME_LIMIT);
        self.summary = line(&self.summary, SUMMARY_LIMIT);
        for category in &mut self.categories {
            *category = line(category, CATEGORY_LIMIT);
        }
        self.categories.retain(|category| !category.is_empty());
        self.categories.truncate(CATEGORY_COUNT_LIMIT);
        self.updated_on = self.updated_on.take().filter(|date| valid_date(date));
        Ok(())
    }
}

/// One page of search results.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct SearchPage {
    /// The entries, in the requested order.
    pub entries: Vec<ProviderEntry>,
    /// Whether another page follows.
    pub has_more: bool,
    /// The number of results on all pages, when the provider counts them.
    pub total: Option<u64>,
}

impl SearchPage {
    /// One page of results.
    #[must_use]
    pub fn new(entries: Vec<ProviderEntry>, has_more: bool, total: Option<u64>) -> Self {
        Self {
            entries,
            has_more,
            total,
        }
    }

    pub(super) fn clean(&mut self, provider: &dyn Provider) -> Result<()> {
        if self.entries.len() > ENTRY_LIMIT {
            return Err(invalid_answer(
                provider.name(),
                &format!("one page has more than {ENTRY_LIMIT} entries"),
            ));
        }
        self.entries
            .iter_mut()
            .try_for_each(|entry| entry.clean(provider))
    }
}

/// One dependency of a provider version, by exact version.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
#[non_exhaustive]
pub struct ProviderDependency {
    /// The package on the same provider.
    pub package: ProviderPackage,
    /// The version that the author named.
    pub version: ProviderPackageVersion,
}

impl ProviderDependency {
    /// A dependency on `version` of `package`.
    #[must_use]
    pub fn new(package: ProviderPackage, version: ProviderPackageVersion) -> Self {
        Self { package, version }
    }
}

/// One version on a package page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct ProviderVersion {
    /// The version.
    pub version: ProviderPackageVersion,
    /// Day of the release, as `YYYY-MM-DD`.
    pub released_on: Option<String>,
    /// Archive size in bytes, when the provider states it.
    pub size: Option<u64>,
}

impl ProviderVersion {
    /// A version with an optional release day and size.
    #[must_use]
    pub fn new(
        version: ProviderPackageVersion,
        released_on: Option<String>,
        size: Option<u64>,
    ) -> Self {
        Self {
            version,
            released_on,
            size,
        }
    }
}

/// The details of one package.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct PackagePage {
    /// The entry as a listing shows it.
    pub entry: ProviderEntry,
    /// Plain text about the package.
    pub description: Option<String>,
    /// The versions, newest first.
    pub versions: Vec<ProviderVersion>,
}

impl PackagePage {
    /// The details of `entry`.
    #[must_use]
    pub fn new(
        entry: ProviderEntry,
        description: Option<String>,
        versions: Vec<ProviderVersion>,
    ) -> Self {
        Self {
            entry,
            description,
            versions,
        }
    }

    pub(super) fn clean(&mut self, provider: &dyn Provider) -> Result<()> {
        self.entry.clean(provider)?;
        self.description = self
            .description
            .take()
            .map(|text| block(&text, DESCRIPTION_LIMIT))
            .filter(|text| !text.is_empty());
        self.versions.truncate(VERSION_LIMIT);
        for version in &mut self.versions {
            version.released_on = version.released_on.take().filter(|date| valid_date(date));
        }
        Ok(())
    }
}

/// What an install of one exact version needs.
///
/// A provider gives no digest that Modn trusts, so the first download is the
/// one that Modn pins.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct ProviderRelease {
    /// The package on the provider.
    pub package: ProviderPackage,
    /// The exact version.
    pub version: ProviderPackageVersion,
    /// The archive on a host of the provider.
    pub download_url: String,
    /// Archive size in bytes, when the provider states it.
    pub size: Option<u64>,
    /// Packages that this version needs.
    pub dependencies: Vec<ProviderDependency>,
}

impl ProviderRelease {
    /// The release of `version` of `package` at `download_url`.
    #[must_use]
    pub fn new(
        package: ProviderPackage,
        version: ProviderPackageVersion,
        download_url: String,
        size: Option<u64>,
        dependencies: Vec<ProviderDependency>,
    ) -> Self {
        Self {
            package,
            version,
            download_url,
            size,
            dependencies,
        }
    }

    pub(super) fn check(&self, provider: &dyn Provider) -> Result<()> {
        if !allowed(&self.download_url, provider.hosts()) {
            return Err(invalid_answer(
                provider.name(),
                "the download is on another host",
            ));
        }
        if self.dependencies.len() > DEPENDENCY_LIMIT {
            return Err(invalid_answer(
                provider.name(),
                &format!("one version has more than {DEPENDENCY_LIMIT} dependencies"),
            ));
        }
        Ok(())
    }
}
