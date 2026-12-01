use super::support::{
    acquire, https_sources, pin, FakeResolver, FakeTransport, FIRST, PEER, SECOND,
};
use crate::acquisition::{ArchiveCache, CacheUse, FetchError, SourceFailure, SourcesError};
use crate::buckets::BucketPackage;
use crate::error::{code_of, ErrorCode};
use crate::progress::OperationControl;
use std::fs;

fn redistributable(digest: &str) -> BucketPackage {
    let mut release = super::support::release(https_sources(), Some(digest));
    release.package.redistributable = true;
    release
}

fn failing_sources() -> FakeTransport {
    let transport = FakeTransport::default();
    transport.fail(FIRST, FetchError::Http(404));
    transport.fail(SECOND, FetchError::Http(410));
    transport
}

#[test]
fn a_peer_serves_a_redistributable_archive_after_every_source_failed() {
    let temporary = tempfile::tempdir().expect("fixture");
    let cache = ArchiveCache::new(temporary.path().join("cache"));
    let bytes = b"peer payload".to_vec();
    let release = redistributable(&pin(&bytes));
    let transport = failing_sources();
    let resolver = FakeResolver::default();
    resolver.peer_serves(&bytes);

    let acquired = acquire(
        &cache,
        &release,
        CacheUse::Refresh,
        &transport,
        &resolver,
        &OperationControl::default(),
    )
    .expect("the peer serves the archive");

    assert_eq!(transport.calls(), vec![FIRST.to_owned(), SECOND.to_owned()]);
    let sources: Vec<&str> = acquired
        .attempts
        .iter()
        .map(|a| a.source.as_str())
        .collect();
    assert_eq!(sources, vec![FIRST, SECOND, PEER]);
    assert!(acquired.attempts[2].succeeded());
    assert_eq!(fs::read(&acquired.path).expect("archive"), bytes);
}

#[test]
fn a_peer_copy_with_other_bytes_is_refused_and_named() {
    let temporary = tempfile::tempdir().expect("fixture");
    let cache = ArchiveCache::new(temporary.path().join("cache"));
    let release = redistributable(&pin(b"pinned payload"));
    let transport = failing_sources();
    let resolver = FakeResolver::default();
    resolver.peer_serves(b"other payload");

    let error = acquire(
        &cache,
        &release,
        CacheUse::Refresh,
        &transport,
        &resolver,
        &OperationControl::default(),
    )
    .expect_err("other bytes never enter the cache");

    let sources = error
        .chain()
        .find_map(|cause| cause.downcast_ref::<SourcesError>())
        .expect("every source is named");
    let last = sources.attempts().last().expect("the peer copy attempt");
    assert_eq!(last.source, "peer copy");
    assert!(
        matches!(last.failure, Some(SourceFailure::DigestMismatch { .. })),
        "{last:?}"
    );
    assert!(cache.entries(None).expect("cache").is_empty());
}

#[test]
fn a_cancelled_peer_lookup_ends_the_acquisition() {
    let temporary = tempfile::tempdir().expect("fixture");
    let cache = ArchiveCache::new(temporary.path().join("cache"));
    let bytes = b"peer payload".to_vec();
    let release = redistributable(&pin(&bytes));
    let resolver = FakeResolver::default();
    resolver.peer_cancels();

    let error = acquire(
        &cache,
        &release,
        CacheUse::Refresh,
        &failing_sources(),
        &resolver,
        &OperationControl::default(),
    )
    .expect_err("a cancelled peer lookup ends the acquisition");

    assert_eq!(code_of(&error), Some(ErrorCode::Cancelled), "{error:#}");
    assert_eq!(resolver.peer_calls(), 1);
}

#[test]
fn a_release_without_redistribution_never_asks_peers() {
    let temporary = tempfile::tempdir().expect("fixture");
    let cache = ArchiveCache::new(temporary.path().join("cache"));
    let bytes = b"private payload".to_vec();
    let release = super::support::release(https_sources(), Some(&pin(&bytes)));
    let transport = failing_sources();
    let resolver = FakeResolver::default();
    resolver.peer_serves(&bytes);

    acquire(
        &cache,
        &release,
        CacheUse::Refresh,
        &transport,
        &resolver,
        &OperationControl::default(),
    )
    .expect_err("no source serves the archive");

    assert_eq!(resolver.peer_calls(), 0);
}
