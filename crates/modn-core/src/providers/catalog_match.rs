use super::{Provider, ProviderPackage};
use crate::buckets::{BucketPackage, PackageSource};
use std::collections::BTreeMap;
use std::ptr;

/// The provider packages that a bucket already carries, with every bucket
/// release that carries one.
///
/// A release carries a package only when its homepage or one of its `https`
/// sources names that package on the provider. A mod name is never compared.
/// The releases keep the order of `releases`, and the first one wins.
#[must_use]
pub fn cataloged_packages<'a>(
    provider: &dyn Provider,
    releases: impl IntoIterator<Item = &'a BucketPackage>,
) -> BTreeMap<ProviderPackage, Vec<&'a BucketPackage>> {
    let mut carried: BTreeMap<_, Vec<&BucketPackage>> = BTreeMap::new();
    for release in releases {
        let sources = release
            .package
            .sources
            .iter()
            .filter_map(|source| match source {
                PackageSource::Https { url } => Some(url),
                _ => None,
            });
        for package in release
            .package
            .homepage
            .iter()
            .chain(sources)
            .filter_map(|url| provider.package_of_url(url))
        {
            let releases = carried.entry(package).or_default();
            let known = releases.last().is_some_and(|last| ptr::eq(*last, release));
            if !known {
                releases.push(release);
            }
        }
    }
    carried
}
