use anyhow::{bail, Result};
use modn_core::buckets::{
    BucketStore, CatalogHost, CatalogSync, CatalogSyncRequest, CatalogSyncSource, GitCatalogSource,
};

pub trait SyncGit {
    fn sync_git(&self, name: &str, source: Option<GitCatalogSource>) -> Result<CatalogSync>;
}

impl SyncGit for BucketStore {
    fn sync_git(&self, name: &str, source: Option<GitCatalogSource>) -> Result<CatalogSync> {
        let host = source.as_ref().map(CatalogHost::from);
        let source = host
            .as_ref()
            .map_or(CatalogSyncSource::Registered, CatalogSyncSource::Host);
        let request = CatalogSyncRequest::new(source, None, None);
        self.sync(name, &request, |source| {
            bail!("a Git sync opened the ZIP source {}", source.url)
        })
    }
}
