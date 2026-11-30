//! `modn scan --match-catalog` and `modn adopt --catalog`: adoption from
//! catalog releases.
//!
//! Each named catalog release is acquired into the verified archive cache,
//! reusing a cached copy, so a manual install can be matched without the
//! original archive. Acquisition never writes to the game.

use crate::catalog_install;
use crate::download::{resolver, HttpTransport};
use anyhow::Result;
use modn_core::acquisition::{CacheUse, SourcePolicy};
use modn_core::buckets::BucketStore;
use modn_core::manager_roots::ManagerRoots;
use modn_core::planning::CandidateSource;
use modn_core::progress::OperationControl;
use std::path::PathBuf;

/// Acquire each catalog release in `targets` and return it as a cached
/// candidate source of `game_id`.
pub(super) fn catalog_sources(
    roots: &ManagerRoots,
    game_id: &str,
    targets: &[String],
    json: bool,
) -> Result<Vec<CandidateSource>> {
    if targets.is_empty() {
        return Ok(Vec::new());
    }
    let catalog = BucketStore::new(roots).snapshot(Some(game_id))?;
    let cache = roots.archive_cache();
    let control = OperationControl::default();
    let mut report = std::io::stderr();
    let resolver = resolver(&[], !json, &mut report);
    let mut sources = Vec::new();
    for target in targets {
        let release = catalog_install::resolve(target, &catalog, json)?;
        let acquired = cache.acquire_release(
            &release,
            CacheUse::Reuse,
            &HttpTransport,
            SourcePolicy::default(),
            &resolver,
            &control,
        )?;
        sources.push(CandidateSource::cached(
            acquired.path,
            release.package.id.clone(),
            release.package.version.clone(),
        ));
    }
    Ok(sources)
}

/// Acquire the catalog release `target` of `game_id` and return the path of
/// its verified cache entry.
pub(super) fn catalog_archive(
    roots: &ManagerRoots,
    game_id: &str,
    target: &str,
    json: bool,
) -> Result<PathBuf> {
    let mut sources = catalog_sources(roots, game_id, &[target.to_owned()], json)?;
    let source = sources.pop().expect("one target gives one source");
    Ok(source.archive)
}
