use super::{
    invalid_answer, PackagePage, Provider, ProviderCategory, ProviderDependency, ProviderEntry,
    ProviderPackage, ProviderPackageVersion, ProviderReads, ProviderRelease, ProviderVersion,
    SearchPage, SearchQuery, SortOrder,
};
use crate::acquisition::percent_encode;
use crate::error::{coded, ErrorCode};
use crate::game_modules::valid_provider_community;
use anyhow::Result;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use std::cmp::Reverse;
use std::fmt::Write;

const NAME: &str = "Thunderstore";
const DOMAIN: &str = "thunderstore.io";
const SITE: &str = "https://thunderstore.io";
const FILES: &str = "https://ccdn.thunderstore.io/live/repository/packages/";

/// The provider for <https://thunderstore.io>.
#[non_exhaustive]
pub struct Thunderstore;

#[derive(Deserialize)]
struct Results {
    count: u64,
    next: Option<String>,
    results: Vec<Item>,
}

#[derive(Deserialize)]
struct Item {
    namespace: String,
    name: String,
    #[serde(default)]
    description: String,
    icon_url: Option<String>,
    download_count: Option<i64>,
    rating_count: Option<i64>,
    last_updated: Option<String>,
    version_created: Option<String>,
    latest_version_number: Option<String>,
    #[serde(default)]
    categories: Vec<Category>,
    is_deprecated: bool,
    is_nsfw: bool,
}

#[derive(Deserialize)]
struct Category {
    id: String,
    name: String,
}

#[derive(Deserialize)]
struct Filters {
    package_categories: Vec<Category>,
}

#[derive(Deserialize)]
struct Version {
    version_number: String,
    datetime_created: String,
}

#[derive(Deserialize)]
struct Release {
    namespace: String,
    name: String,
    version_number: String,
    download_url: String,
    dependencies: Vec<String>,
    is_active: bool,
}

fn parse<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    serde_json::from_slice(bytes).map_err(|error| invalid_answer(NAME, &error.to_string()))
}

fn package_of(namespace: &str, name: &str) -> Result<ProviderPackage> {
    ProviderPackage::new(&format!("{namespace}/{name}"))
        .ok()
        .filter(|package| package.as_str().matches('/').count() == 1)
        .ok_or_else(|| invalid_answer(NAME, &format!("bad package {namespace}/{name}")))
}

fn version_of(version: &str) -> Result<ProviderPackageVersion> {
    ProviderPackageVersion::new(version).map_err(|error| invalid_answer(NAME, &error.to_string()))
}

fn day(time: Option<&str>) -> Option<String> {
    time?.get(..10).map(str::to_owned)
}

fn known(count: Option<i64>) -> Option<u64> {
    u64::try_from(count?).ok()
}

fn require_team(package: &ProviderPackage) -> Result<&str> {
    let package = package.as_str();
    if package.matches('/').count() == 1 {
        return Ok(package);
    }
    Err(coded(
        ErrorCode::ModNotFound,
        format!("{NAME} names a package as team/name, not {package}"),
    ))
}

// Splits `Team-Name-1.2.3`. A team may have a hyphen, a name has none.
fn full_name(value: &str) -> Option<(ProviderPackage, ProviderPackageVersion)> {
    let mut parts = value.rsplitn(3, '-');
    let (version, name, team) = (parts.next()?, parts.next()?, parts.next()?);
    Some((
        package_of(team, name).ok()?,
        ProviderPackageVersion::new(version).ok()?,
    ))
}

impl Item {
    fn entry(self, community: &str) -> Result<ProviderEntry> {
        let package = package_of(&self.namespace, &self.name)?;
        let page = format!("{SITE}/c/{community}/p/{package}/");
        let name = self.name.replace('_', " ");
        let mut entry = ProviderEntry::new(package, name, self.namespace, page);
        entry.summary = self.description;
        entry.version = self
            .latest_version_number
            .as_deref()
            .map(version_of)
            .transpose()?;
        entry.image_url = self.icon_url;
        entry.categories = self.categories.into_iter().map(|it| it.name).collect();
        entry.downloads = known(self.download_count);
        entry.rating = known(self.rating_count);
        entry.updated_on = day(self.last_updated.or(self.version_created).as_deref());
        entry.deprecated = self.is_deprecated;
        entry.adult = self.is_nsfw;
        Ok(entry)
    }
}

impl Provider for Thunderstore {
    fn id(&self) -> &'static str {
        "thunderstore"
    }

    fn name(&self) -> &'static str {
        NAME
    }

    fn hosts(&self) -> &'static [&'static str] {
        &["thunderstore.io", "ccdn.thunderstore.io"]
    }

    fn search(&self, reads: &ProviderReads<'_>, query: &SearchQuery) -> Result<SearchPage> {
        let community = &query.community;
        for category in &query.categories {
            if !category.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(coded(
                    ErrorCode::InvalidArguments,
                    format!("a category ID of {NAME} is a number, not {category}"),
                ));
            }
        }
        let sort = match query.sort {
            SortOrder::Updated => "last-updated",
            SortOrder::Newest => "newest",
            SortOrder::Downloads => "most-downloaded",
            SortOrder::Rating => "top-rated",
        };
        let mut url = format!(
            "{SITE}/api/cyberstorm/listing/{community}/?page={}&ordering={sort}&deprecated={}&nsfw={}",
            query.page, query.deprecated, query.adult
        );
        if !query.text.is_empty() {
            let _ = write!(url, "&q={}", percent_encode(&query.text));
        }
        for category in &query.categories {
            let _ = write!(url, "&included_categories={}", percent_encode(category));
        }
        let page: Results = parse(&reads.get(&url)?)?;
        let entries: Result<Vec<_>> = page
            .results
            .into_iter()
            .map(|item| item.entry(community))
            .collect();
        Ok(SearchPage::new(
            entries?,
            page.next.is_some(),
            Some(page.count),
        ))
    }

    fn categories(
        &self,
        reads: &ProviderReads<'_>,
        community: &str,
    ) -> Result<Vec<ProviderCategory>> {
        let url = format!("{SITE}/api/cyberstorm/community/{community}/filters/");
        let filters: Filters = parse(&reads.get(&url)?)?;
        Ok(filters
            .package_categories
            .into_iter()
            .map(|category| ProviderCategory::new(category.id, category.name))
            .collect())
    }

    fn package(
        &self,
        reads: &ProviderReads<'_>,
        community: &str,
        package: &ProviderPackage,
    ) -> Result<PackagePage> {
        let name = require_team(package)?;
        let url = format!("{SITE}/api/cyberstorm/listing/{community}/{name}/");
        let entry = parse::<Item>(&reads.get(&url)?)?.entry(community)?;
        let url = format!("{SITE}/api/cyberstorm/package/{name}/versions/");
        let mut versions: Vec<Version> = parse(&reads.get(&url)?)?;
        versions.sort_by_key(|version| Reverse(version.datetime_created.clone()));
        let versions: Result<Vec<_>> = versions
            .iter()
            .map(|version| {
                Ok(ProviderVersion::new(
                    version_of(&version.version_number)?,
                    day(Some(&version.datetime_created)),
                    None,
                ))
            })
            .collect();
        Ok(PackagePage::new(entry, None, versions?))
    }

    fn release(
        &self,
        reads: &ProviderReads<'_>,
        _: &str,
        package: &ProviderPackage,
        version: &ProviderPackageVersion,
    ) -> Result<ProviderRelease> {
        let name = require_team(package)?;
        let url = format!("{SITE}/api/experimental/package/{name}/{version}/");
        let release: Release = parse(&reads.get(&url)?)?;
        if !release.is_active {
            return Err(coded(
                ErrorCode::ModNotFound,
                format!("{NAME} withdrew version {version} of {package}"),
            ));
        }
        let dependencies: Result<Vec<_>> = release
            .dependencies
            .iter()
            .map(|needed| {
                full_name(needed)
                    .map(|(package, version)| ProviderDependency::new(package, version))
                    .ok_or_else(|| invalid_answer(NAME, &format!("bad dependency {needed}")))
            })
            .collect();
        Ok(ProviderRelease::new(
            package_of(&release.namespace, &release.name)?,
            version_of(&release.version_number)?,
            release.download_url,
            None,
            dependencies?,
        ))
    }

    fn package_of_url(&self, url: &str) -> Option<ProviderPackage> {
        if let Some(file) = url.strip_prefix(FILES) {
            return Some(full_name(file.strip_suffix(".zip")?)?.0);
        }
        let (host, path) = url.strip_prefix("https://")?.split_once('/')?;
        let community = host.strip_suffix(DOMAIN)?.strip_suffix('.');
        if host != DOMAIN && !community.is_some_and(valid_provider_community) {
            return None;
        }
        let path = path.split(['?', '#']).next()?;
        let parts: Vec<&str> = path.trim_end_matches('/').split('/').collect();
        let (team, name) = match parts[..] {
            ["package", "download", team, name, _] => (team, name),
            ["c", _, "p", team, name, ..] | ["package", team, name, ..] => (team, name),
            _ => return None,
        };
        package_of(team, name).ok()
    }
}

#[cfg(test)]
mod tests;
