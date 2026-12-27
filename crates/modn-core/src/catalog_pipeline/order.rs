use crate::buckets::{BucketPackage, BucketSnapshot};
use crate::transactions::CatalogRelease;
use anyhow::Result;

#[derive(Debug)]
pub(super) struct OrderedRelease {
    pub(super) package: BucketPackage,
    pub(super) release: CatalogRelease,
}

pub(super) fn resolve(
    catalog: &BucketSnapshot,
    companions: &[BucketPackage],
    selected: &BucketPackage,
) -> Result<Vec<OrderedRelease>> {
    let ordered = catalog.install_order_with(companions, selected)?;
    ordered
        .into_iter()
        .map(|package| {
            let release = catalog.release(&package)?;
            Ok(OrderedRelease { package, release })
        })
        .collect()
}
