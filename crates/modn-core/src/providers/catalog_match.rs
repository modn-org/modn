use super::{Provider, ProviderPackage};
use crate::buckets::{BucketPackage, PackageSource};
use std::collections::BTreeMap;

/// The provider packages that a bucket already carries, with the bucket
/// release that wins.
///
/// A release carries a package only when its homepage or one of its `https`
/// sources names that package on the provider. A mod name is never compared.
/// The first release wins when several carry one package.
#[must_use]
pub fn cataloged_packages<'a>(
    provider: &dyn Provider,
    releases: impl IntoIterator<Item = &'a BucketPackage>,
) -> BTreeMap<ProviderPackage, &'a BucketPackage> {
    let mut carried = BTreeMap::new();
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
            carried.entry(package).or_insert(release);
        }
    }
    carried
}
