use super::{CatalogSync, CatalogSyncRequest, CatalogSyncSource};
use crate::buckets::{
    BucketStore, CatalogExpectation, CatalogHost, GitCatalogSource, ZipCatalogSource,
};
use anyhow::{bail, Result};
use std::io::Read;

pub(in crate::buckets) trait SyncFixture {
    fn sync_git(&self, name: &str, source: Option<GitCatalogSource>) -> Result<CatalogSync>;

    fn sync_zip(
        &self,
        name: &str,
        source: Option<ZipCatalogSource>,
        open: impl FnMut(&ZipCatalogSource) -> Result<Box<dyn Read>>,
    ) -> Result<CatalogSync>;
}

impl SyncFixture for BucketStore {
    fn sync_git(&self, name: &str, source: Option<GitCatalogSource>) -> Result<CatalogSync> {
        sync_expecting(
            self,
            name,
            source.as_ref().map(CatalogHost::from),
            None,
            no_zip,
        )
    }

    fn sync_zip(
        &self,
        name: &str,
        source: Option<ZipCatalogSource>,
        open: impl FnMut(&ZipCatalogSource) -> Result<Box<dyn Read>>,
    ) -> Result<CatalogSync> {
        sync_expecting(
            self,
            name,
            source.as_ref().map(CatalogHost::from),
            None,
            open,
        )
    }
}

pub(in crate::buckets) fn sync_expecting(
    store: &BucketStore,
    name: &str,
    host: Option<CatalogHost>,
    expected: Option<&CatalogExpectation>,
    open: impl FnMut(&ZipCatalogSource) -> Result<Box<dyn Read>>,
) -> Result<CatalogSync> {
    store.sync(
        name,
        &CatalogSyncRequest {
            source: host
                .as_ref()
                .map_or(CatalogSyncSource::Registered, CatalogSyncSource::Host),
            expected,
            followed: None,
        },
        open,
    )
}

pub(in crate::buckets) fn no_zip(source: &ZipCatalogSource) -> Result<Box<dyn Read>> {
    bail!("a Git sync opened the ZIP source {}", source.url)
}
