use super::RecordedArchive;
use crate::acquisition::{
    source_cache_url, ArchiveCache, CacheKey, FetchError, GitCacheKey, PlannedAction, SourceBody,
    SourceCandidate, SourceFailure, SourcePolicy, SourceTransport, SourcesError,
};
use crate::buckets::PackageSource;
use crate::error::{code_of, coded, ErrorCode};
use crate::progress::{CancellationToken, OperationControl};
use serde_json::json;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

const GAME: &str = "test-game";
const MOD: &str = "example";
const VERSION: &str = "1.0";
const HTTPS_URL: &str = "https://fixture.invalid/example.zip";
const GITHUB_URL: &str = "https://github.com/fixture/project/releases/download/v1/example.zip";
const GIT_COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

fn pin(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

fn source(value: serde_json::Value) -> PackageSource {
    serde_json::from_value(value).expect("fixture source")
}

fn github_source() -> PackageSource {
    source(json!({
        "kind": "github-release",
        "repository": "fixture/project",
        "tag": "v1",
        "asset": "example.zip"
    }))
}

fn nexus_source() -> PackageSource {
    source(json!({
        "kind": "nexus",
        "game_domain": "cyberpunk2077",
        "mod_id": 6945,
        "file_id": 123456,
        "file_name": "NexusMod.zip"
    }))
}

fn git_source() -> PackageSource {
    source(json!({
        "kind": "git",
        "repository": "fixture/project",
        "commit": GIT_COMMIT
    }))
}

fn recorded<'a>(source: &'a PackageSource, blake3: &'a str) -> RecordedArchive<'a> {
    RecordedArchive {
        game_id: GAME,
        mod_id: MOD,
        version: VERSION,
        source,
        blake3,
    }
}

fn seed_entry(cache: &ArchiveCache, source: &PackageSource, digest: &str, bytes: &[u8]) -> PathBuf {
    fs::create_dir_all(cache.root()).expect("cache directory");
    let path = match source {
        PackageSource::Git { commit, .. } => {
            let key = GitCacheKey::new(GAME, MOD, VERSION, commit);
            cache.git_path(&key, digest)
        }
        _ => {
            let url = source_cache_url(source)
                .expect("cache URL")
                .expect("source has a cache URL");
            let key = CacheKey::new(GAME, MOD, VERSION, &url, digest);
            cache.path(&key)
        }
    };
    fs::write(&path, bytes).expect("cache entry");
    path
}

fn file_names(root: &Path) -> Vec<String> {
    let Ok(reader) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut names: Vec<String> = reader
        .map(|entry| {
            entry
                .expect("cache entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

struct FakeTransport {
    replies: RefCell<BTreeMap<String, Vec<u8>>>,
    calls: RefCell<Vec<String>>,
}

impl FakeTransport {
    fn new() -> Self {
        Self {
            replies: RefCell::new(BTreeMap::new()),
            calls: RefCell::new(Vec::new()),
        }
    }

    fn respond(&self, url: &str, bytes: &[u8]) {
        self.replies
            .borrow_mut()
            .insert(url.to_owned(), bytes.to_vec());
    }

    fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }
}

impl SourceTransport for FakeTransport {
    fn open(&self, url: &str, _policy: &SourcePolicy) -> Result<SourceBody, FetchError> {
        self.calls.borrow_mut().push(url.to_owned());
        let bytes = self
            .replies
            .borrow()
            .get(url)
            .expect("unexpected fixture request")
            .clone();
        Ok(SourceBody::new(Box::new(Cursor::new(bytes)), None))
    }
}

fn cancelled_control() -> OperationControl {
    let token = CancellationToken::new();
    token.cancel();
    OperationControl::new(token, |_| {})
}

fn never_resolve(action: &PlannedAction) -> anyhow::Result<Option<SourceCandidate>> {
    panic!("cache hit called the candidate resolver: {action:?}");
}

#[test]
fn cached_recorded_returns_verified_hits_for_every_source_without_writing() {
    let sources = [
        source(json!({"kind": "https", "url": HTTPS_URL})),
        github_source(),
        nexus_source(),
        git_source(),
    ];
    for source in sources {
        let temporary = tempfile::tempdir().expect("fixture");
        let cache = ArchiveCache::new(temporary.path().join("cache"));
        let bytes = b"recorded payload";
        let digest = pin(bytes);
        let expected = seed_entry(&cache, &source, &digest, bytes);
        let before = file_names(cache.root());
        let record = recorded(&source, &digest);
        assert_eq!(
            cache.cached_recorded(&record).expect("lookup"),
            Some(expected),
            "verified hit missing for {source:?}"
        );
        assert_eq!(
            file_names(cache.root()),
            before,
            "lookup wrote in cache for {source:?}"
        );
        assert!(
            !cache.root().join(".digest-index.json").exists(),
            "lookup wrote the index for {source:?}"
        );
    }
}

#[test]
fn cached_recorded_scans_aliases_without_writing_the_index() {
    let temporary = tempfile::tempdir().expect("fixture");
    let cache = ArchiveCache::new(temporary.path().join("cache"));
    let bytes = b"alias payload";
    let digest = pin(bytes);
    fs::create_dir_all(cache.root()).expect("cache directory");
    let stored = cache.root().join("other-game#other#1#abc1234.zip");
    fs::write(&stored, bytes).expect("alias entry");
    let source = source(json!({"kind": "https", "url": HTTPS_URL}));
    let before = file_names(cache.root());
    assert_eq!(
        cache
            .cached_recorded(&recorded(&source, &digest))
            .expect("lookup"),
        Some(stored)
    );
    assert_eq!(file_names(cache.root()), before);
    assert!(!cache.root().join(".digest-index.json").exists());
}

#[test]
fn cached_recorded_refuses_tampered_mismatched_and_invalid_digests() {
    let temporary = tempfile::tempdir().expect("fixture");
    let cache = ArchiveCache::new(temporary.path().join("cache"));
    let bytes = b"genuine";
    let genuine = pin(bytes);
    let other = pin(b"other");
    let https = source(json!({"kind": "https", "url": HTTPS_URL}));
    let path = seed_entry(&cache, &https, &genuine, bytes);
    assert_eq!(
        cache
            .cached_recorded(&recorded(&https, &other))
            .expect("lookup"),
        None
    );
    assert_eq!(fs::read(&path).expect("entry"), bytes);
    fs::write(&path, b"tampered").expect("tamper");
    assert_eq!(
        cache
            .cached_recorded(&recorded(&https, &genuine))
            .expect("lookup"),
        None
    );
    assert_eq!(fs::read(&path).expect("entry"), b"tampered");
    let error = cache
        .cached_recorded(&recorded(&https, "not-a-digest"))
        .expect_err("invalid digest");
    assert!(error.to_string().contains("BLAKE3"), "{error}");
    let git = git_source();
    let git_path = seed_entry(&cache, &git, &genuine, bytes);
    assert_eq!(
        cache
            .cached_recorded(&recorded(&git, &other))
            .expect("lookup"),
        None
    );
    fs::write(&git_path, b"tampered git").expect("tamper git");
    assert_eq!(
        cache
            .cached_recorded(&recorded(&git, &genuine))
            .expect("lookup"),
        None
    );
}

#[test]
fn acquire_recorded_returns_a_cache_hit_with_no_network_or_index_write() {
    let temporary = tempfile::tempdir().expect("fixture");
    let cache = ArchiveCache::new(temporary.path().join("cache"));
    let bytes = b"cached recorded payload";
    let digest = pin(bytes);
    let https = source(json!({"kind": "https", "url": HTTPS_URL}));
    let expected = seed_entry(&cache, &https, &digest, bytes);
    let before = file_names(cache.root());
    let transport = FakeTransport::new();
    let path = cache
        .acquire_recorded(
            &recorded(&https, &digest),
            &transport,
            SourcePolicy::default(),
            never_resolve,
            &OperationControl::default(),
        )
        .expect("cache hit");
    assert_eq!(path, expected);
    assert!(transport.calls().is_empty());
    assert_eq!(file_names(cache.root()), before);
    assert!(!cache.root().join(".digest-index.json").exists());

    let error = cache
        .acquire_recorded(
            &recorded(&https, &digest),
            &transport,
            SourcePolicy::default(),
            never_resolve,
            &cancelled_control(),
        )
        .expect_err("a cancelled read stops");
    assert_eq!(code_of(&error), Some(ErrorCode::Cancelled));
    assert!(transport.calls().is_empty());
    assert_eq!(file_names(cache.root()), before);
}

#[test]
fn acquire_recorded_refetches_an_https_source_and_stores_one_verified_entry() {
    let temporary = tempfile::tempdir().expect("fixture");
    let cache = ArchiveCache::new(temporary.path().join("cache"));
    let bytes = b"refetched https payload";
    let digest = pin(bytes);
    let https = source(json!({"kind": "https", "url": HTTPS_URL}));
    let transport = FakeTransport::new();
    transport.respond(HTTPS_URL, bytes);
    let path = cache
        .acquire_recorded(
            &recorded(&https, &digest),
            &transport,
            SourcePolicy::default(),
            never_resolve,
            &OperationControl::default(),
        )
        .expect("https refetch");
    assert_eq!(transport.calls(), vec![HTTPS_URL.to_owned()]);
    assert_eq!(fs::read(&path).expect("archive"), bytes);
    assert_eq!(cache.entries(Some(MOD)).expect("entries").len(), 1);
    assert!(cache.root().join(".digest-index.json").is_file());
}

#[test]
fn acquire_recorded_resolves_a_github_candidate_and_refetches_it() {
    let temporary = tempfile::tempdir().expect("fixture");
    let cache = ArchiveCache::new(temporary.path().join("cache"));
    let bytes = b"refetched github payload";
    let digest = pin(bytes);
    let github = github_source();
    let transport = FakeTransport::new();
    transport.respond(GITHUB_URL, bytes);
    let mut actions = Vec::new();
    let path = cache
        .acquire_recorded(
            &recorded(&github, &digest),
            &transport,
            SourcePolicy::default(),
            |action| {
                actions.push(action.clone());
                Ok(Some(SourceCandidate::fetch(GITHUB_URL)))
            },
            &OperationControl::default(),
        )
        .expect("github refetch");
    assert_eq!(actions.len(), 1);
    assert!(matches!(
        &actions[0],
        PlannedAction::Github { selector, expected }
            if selector.repository == "fixture/project"
                && selector.tag == "v1"
                && selector.asset == "example.zip"
                && expected == GITHUB_URL
    ));
    assert_eq!(transport.calls(), vec![GITHUB_URL.to_owned()]);
    assert_eq!(fs::read(&path).expect("archive"), bytes);
    assert_eq!(cache.entries(Some(MOD)).expect("entries").len(), 1);
}

#[test]
fn acquire_recorded_reports_resolver_failures_like_a_release() {
    let temporary = tempfile::tempdir().expect("fixture");
    let cache = ArchiveCache::new(temporary.path().join("cache"));
    let digest = pin(b"unused");
    let github = github_source();
    let transport = FakeTransport::new();
    let record = recorded(&github, &digest);
    let error = cache
        .acquire_recorded(
            &record,
            &transport,
            SourcePolicy::default(),
            |_| Ok(None),
            &OperationControl::default(),
        )
        .expect_err("no candidate refuses the source");
    assert_eq!(code_of(&error), Some(ErrorCode::DownloadFailed));
    let sources = error
        .downcast_ref::<SourcesError>()
        .expect("the failure report is a SourcesError");
    assert_eq!(sources.attempts().len(), 1);
    assert!(matches!(
        sources.attempts()[0].failure,
        Some(SourceFailure::Refused(_))
    ));
    assert!(transport.calls().is_empty());

    let error = cache
        .acquire_recorded(
            &record,
            &transport,
            SourcePolicy::default(),
            |_| Err(anyhow::anyhow!("metadata failed")),
            &OperationControl::default(),
        )
        .expect_err("resolver error refuses the source");
    assert_eq!(code_of(&error), Some(ErrorCode::DownloadFailed));
    assert!(
        format!("{error:#}").contains("metadata failed"),
        "{error:#}"
    );
    assert!(transport.calls().is_empty());

    let error = cache
        .acquire_recorded(
            &record,
            &transport,
            SourcePolicy::default(),
            |_| Err(coded(ErrorCode::Cancelled, "cancelled")),
            &OperationControl::default(),
        )
        .expect_err("cancellation propagates");
    assert_eq!(code_of(&error), Some(ErrorCode::Cancelled));
    assert!(transport.calls().is_empty());
}

#[test]
fn acquire_recorded_refuses_missing_git_and_nexus_archives_with_undo_failed() {
    let temporary = tempfile::tempdir().expect("fixture");
    let cache = ArchiveCache::new(temporary.path().join("cache"));
    let digest = pin(b"missing");
    let transport = FakeTransport::new();
    let git = git_source();
    let error = cache
        .acquire_recorded(
            &recorded(&git, &digest),
            &transport,
            SourcePolicy::default(),
            never_resolve,
            &OperationControl::default(),
        )
        .expect_err("missing git archive is refused");
    assert_eq!(code_of(&error), Some(ErrorCode::UndoFailed));
    assert_eq!(
        error.to_string(),
        "the recorded archive is no longer cached and this git release cannot be fetched again; reinstall it from the catalog"
    );

    let nexus = nexus_source();
    let error = cache
        .acquire_recorded(
            &recorded(&nexus, &digest),
            &transport,
            SourcePolicy::default(),
            never_resolve,
            &OperationControl::default(),
        )
        .expect_err("missing nexus archive is refused");
    assert_eq!(code_of(&error), Some(ErrorCode::UndoFailed));
    assert_eq!(
        error.to_string(),
        "the recorded archive is no longer cached and a Nexus download needs a new nxm link; reinstall it from the catalog"
    );
    assert!(transport.calls().is_empty());
    assert!(!cache.root().exists(), "refused lookup wrote cache state");
}
