use super::{NexusFileMetadata, NexusFileRef, UncatalogedNexus};
use crate::acquisition::{
    ArchiveCache, CacheUse, NexusApiKey, NexusDownloadGrant, NexusGameDomain, NexusRequest, Origin,
};
use anyhow::{anyhow, bail, Result};
use serde_json::json;
use std::cell::RefCell;
use std::io::Cursor;
use std::rc::Rc;

const API_KEY: &str = "api-key_secret";
const GRANT_KEY: &str = "grant-key_secret";
const EXPIRES: u64 = 1_760_000_000;
const NOW: u64 = 1_700_000_000;
const CDN_URL: &str = "https://cf-files.nexus-cdn.com/123/456/Mod.zip?md5=signedtoken&expires=9999";
const DOMAIN: &str = "cyberpunk2077";

fn api_key() -> NexusApiKey {
    NexusApiKey::new(API_KEY).unwrap()
}

fn grant() -> NexusDownloadGrant {
    NexusDownloadGrant::new(GRANT_KEY, EXPIRES).unwrap()
}

fn reference() -> NexusFileRef {
    NexusFileRef::new(DOMAIN, 123, 456).unwrap()
}

fn pin(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

fn metadata_body(file_name: &str) -> Vec<u8> {
    metadata_body_for(123, 456, file_name)
}

fn metadata_body_for(mod_id: u64, file_id: u64, file_name: &str) -> Vec<u8> {
    json!({
        "file_id": file_id,
        "mod_id": mod_id,
        "file_name": file_name,
        "name": "Main File",
        "version": "1.0"
    })
    .to_string()
    .into_bytes()
}

fn link_body(uri: &str) -> Vec<u8> {
    json!([{"name": "Main", "short_name": "main", "URI": uri}])
        .to_string()
        .into_bytes()
}

fn assert_secret_free(text: &str) {
    for secret in [
        API_KEY,
        GRANT_KEY,
        &EXPIRES.to_string(),
        "signedtoken",
        "md5=",
    ] {
        assert!(!text.contains(secret), "secret {secret:?} in: {text}");
    }
}

type RecordedRequests = Vec<(String, Vec<(String, String)>)>;

struct MockApi {
    metadata_status: u16,
    metadata: Vec<u8>,
    link_status: u16,
    link: Vec<u8>,
    requests: RefCell<RecordedRequests>,
}

impl MockApi {
    fn new(metadata: Vec<u8>, link: Vec<u8>) -> Rc<Self> {
        Rc::new(Self {
            metadata_status: 200,
            metadata,
            link_status: 200,
            link,
            requests: RefCell::new(Vec::new()),
        })
    }

    fn fetch(&self, request: &NexusRequest) -> Result<(u16, Cursor<Vec<u8>>)> {
        let url = request.url_for_transport().to_owned();
        self.requests
            .borrow_mut()
            .push((url.clone(), request.headers().to_vec()));
        if url.contains("download_link.json") {
            Ok((self.link_status, Cursor::new(self.link.clone())))
        } else {
            Ok((self.metadata_status, Cursor::new(self.metadata.clone())))
        }
    }

    fn urls(&self) -> Vec<String> {
        self.requests
            .borrow()
            .iter()
            .map(|(url, _)| url.clone())
            .collect()
    }
}

fn open_recording(
    opened: &Rc<RefCell<Vec<String>>>,
    bytes: &[u8],
) -> impl FnOnce(&crate::acquisition::NexusDownloadUrl) -> Result<Cursor<Vec<u8>>> {
    let opened = Rc::clone(opened);
    let bytes = bytes.to_vec();
    move |url: &crate::acquisition::NexusDownloadUrl| {
        opened.borrow_mut().push(url.as_str().to_owned());
        Ok(Cursor::new(bytes))
    }
}

fn assert_cache_empty(cache: &ArchiveCache) {
    assert!(
        cache.entries(None).unwrap().is_empty(),
        "cache must hold no entry"
    );
    if let Ok(entries) = std::fs::read_dir(cache.root()) {
        assert_eq!(entries.count(), 0, "cache directory must hold no file");
    }
}

#[test]
fn premium_flow_resolves_metadata_and_caches_the_archive() {
    let dir = tempfile::tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    let body = b"archive bytes".to_vec();
    let mock = MockApi::new(metadata_body("Mod.zip"), link_body(CDN_URL));
    let opened = Rc::new(RefCell::new(Vec::new()));
    let mut fetch = |request: &NexusRequest| mock.fetch(request);

    let acquired: UncatalogedNexus = reference()
        .acquire(
            &cache,
            &api_key(),
            None,
            CacheUse::Reuse,
            NOW,
            &mut fetch,
            open_recording(&opened, &body),
        )
        .unwrap();

    assert_eq!(acquired.origin, Origin::Download);
    assert_eq!(acquired.blake3, pin(&body));
    assert_eq!(std::fs::read(&acquired.path).unwrap(), body);
    let metadata: &NexusFileMetadata = &acquired.metadata;
    assert_eq!(metadata.game_domain().as_str(), DOMAIN);
    assert_eq!(metadata.mod_id(), 123);
    assert_eq!(metadata.file_id(), 456);
    assert_eq!(metadata.file_name(), "Mod.zip");
    assert_eq!(metadata.name(), Some("Main File"));
    assert_eq!(metadata.version(), Some("1.0"));

    let urls = mock.urls();
    assert_eq!(
        urls,
        [
            "https://api.nexusmods.com/v1/games/cyberpunk2077/mods/123/files/456.json",
            "https://api.nexusmods.com/v1/games/cyberpunk2077/mods/123/files/456/download_link.json",
        ]
    );
    for (_, headers) in mock.requests.borrow().iter() {
        assert!(
            headers
                .iter()
                .any(|(name, value)| name == "apikey" && value == API_KEY),
            "every API request carries the key header"
        );
    }
    assert_eq!(*opened.borrow(), [CDN_URL.to_owned()]);
    assert_eq!(cache.entries(None).unwrap().len(), 1);
    assert_secret_free(&acquired.path.to_string_lossy());
    assert_secret_free(&format!("{acquired:?}"));

    let again_mock = MockApi::new(metadata_body("Mod.zip"), link_body(CDN_URL));
    let mut fetch = |request: &NexusRequest| again_mock.fetch(request);
    let reused = reference()
        .acquire(
            &cache,
            &api_key(),
            None,
            CacheUse::Reuse,
            NOW,
            &mut fetch,
            |_url: &crate::acquisition::NexusDownloadUrl| -> Result<Cursor<Vec<u8>>> {
                bail!("the CDN must not open on a reuse hit")
            },
        )
        .unwrap();
    assert_eq!(reused.origin, Origin::Cache);
    assert_eq!(reused.path, acquired.path);
    assert_eq!(reused.blake3, pin(&body));
    assert_eq!(again_mock.urls().len(), 1, "only the metadata request runs");
}

#[test]
fn free_flow_sends_the_grant_only_to_the_download_link_request() {
    let dir = tempfile::tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    let body = b"free archive".to_vec();
    let mock = MockApi::new(metadata_body("Mod.7z"), link_body(CDN_URL));
    let opened = Rc::new(RefCell::new(Vec::new()));
    let mut fetch = |request: &NexusRequest| mock.fetch(request);

    let acquired = reference()
        .acquire(
            &cache,
            &api_key(),
            Some(&grant()),
            CacheUse::Reuse,
            NOW,
            &mut fetch,
            open_recording(&opened, &body),
        )
        .unwrap();

    assert_eq!(acquired.metadata.file_name(), "Mod.7z");
    let urls = mock.urls();
    assert!(
        !urls[0].contains('?'),
        "the metadata request carries no grant query: {}",
        urls[0]
    );
    assert_eq!(
        urls[1],
        format!(
            "https://api.nexusmods.com/v1/games/cyberpunk2077/mods/123/files/456/download_link.json?key={GRANT_KEY}&expires={EXPIRES}"
        )
    );
    assert_secret_free(&format!("{acquired:?}"));
    assert_secret_free(&acquired.path.to_string_lossy());
}

#[test]
fn an_expired_grant_fails_before_any_request() {
    let dir = tempfile::tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    let mock = MockApi::new(metadata_body("Mod.zip"), link_body(CDN_URL));
    let mut fetch = |request: &NexusRequest| mock.fetch(request);
    let expired = NexusDownloadGrant::new(GRANT_KEY, NOW - 1).unwrap();

    let error = reference()
        .acquire(
            &cache,
            &api_key(),
            Some(&expired),
            CacheUse::Reuse,
            NOW,
            &mut fetch,
            |_url: &crate::acquisition::NexusDownloadUrl| -> Result<Cursor<Vec<u8>>> {
                bail!("the CDN must not open for an expired grant")
            },
        )
        .unwrap_err();

    let message = format!("{error:#}");
    assert!(message.contains("expired"), "{message}");
    assert_secret_free(&message);
    assert!(mock.requests.borrow().is_empty());
    assert_cache_empty(&cache);
}

#[test]
fn a_rejected_grant_fails_cleanly_without_a_cache_entry() {
    let dir = tempfile::tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    let mock = Rc::new(MockApi {
        metadata_status: 200,
        metadata: metadata_body("Mod.zip"),
        link_status: 400,
        link: Vec::new(),
        requests: RefCell::new(Vec::new()),
    });
    let mut fetch = |request: &NexusRequest| mock.fetch(request);

    let error = reference()
        .acquire(
            &cache,
            &api_key(),
            Some(&grant()),
            CacheUse::Reuse,
            NOW,
            &mut fetch,
            |_url: &crate::acquisition::NexusDownloadUrl| -> Result<Cursor<Vec<u8>>> {
                bail!("the CDN must not open when the grant is rejected")
            },
        )
        .unwrap_err();

    let message = format!("{error:#}");
    assert!(message.contains("invalid or expired"), "{message}");
    assert_secret_free(&message);
    assert_cache_empty(&cache);
}

#[test]
fn a_rar_archive_is_refused_before_the_download_link_request() {
    let dir = tempfile::tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    let mock = MockApi::new(metadata_body("Mod.rar"), link_body(CDN_URL));
    let mut fetch = |request: &NexusRequest| mock.fetch(request);

    let error = reference()
        .acquire(
            &cache,
            &api_key(),
            None,
            CacheUse::Reuse,
            NOW,
            &mut fetch,
            |_url: &crate::acquisition::NexusDownloadUrl| -> Result<Cursor<Vec<u8>>> {
                bail!("the CDN must not open for a rar archive")
            },
        )
        .unwrap_err();

    let message = format!("{error:#}");
    assert!(message.contains(".rar is not supported"), "{message}");
    assert_eq!(mock.urls().len(), 1, "only the metadata request runs");
    assert_cache_empty(&cache);
}

#[test]
fn a_non_nexus_cdn_host_is_refused_without_opening_it() {
    let dir = tempfile::tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    let mock = MockApi::new(
        metadata_body("Mod.zip"),
        link_body("https://evil.example.com/123/456/Mod.zip?md5=signedtoken"),
    );
    let opened = Rc::new(RefCell::new(Vec::new()));
    let mut fetch = |request: &NexusRequest| mock.fetch(request);

    let error = reference()
        .acquire(
            &cache,
            &api_key(),
            None,
            CacheUse::Reuse,
            NOW,
            &mut fetch,
            open_recording(&opened, b"archive bytes"),
        )
        .unwrap_err();

    let message = format!("{error:#}");
    assert!(message.contains("not a Nexus host"), "{message}");
    assert_secret_free(&message);
    assert!(opened.borrow().is_empty());
    assert_cache_empty(&cache);
}

#[test]
fn an_oversized_archive_is_refused_without_a_cache_entry() {
    let dir = tempfile::tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    let mock = MockApi::new(metadata_body("Mod.zip"), link_body(CDN_URL));
    let mut fetch = |request: &NexusRequest| mock.fetch(request);

    let error = reference()
        .acquire_limited(
            &cache,
            &api_key(),
            None,
            CacheUse::Reuse,
            NOW,
            8,
            &mut fetch,
            |_url: &crate::acquisition::NexusDownloadUrl| -> Result<Cursor<Vec<u8>>> {
                Ok(Cursor::new(vec![0_u8; 9]))
            },
        )
        .unwrap_err();

    let message = format!("{error:#}");
    assert!(message.contains("exceeds 8 bytes"), "{message}");
    assert_secret_free(&message);
    assert_cache_empty(&cache);
}

#[test]
fn metadata_status_errors_map_without_secrets() {
    for (status, expected) in [(401, "API key"), (404, "not found"), (429, "rate limit")] {
        let dir = tempfile::tempdir().unwrap();
        let cache = ArchiveCache::new(dir.path().join("cache"));
        let mock = Rc::new(MockApi {
            metadata_status: status,
            metadata: Vec::new(),
            link_status: 200,
            link: link_body(CDN_URL),
            requests: RefCell::new(Vec::new()),
        });
        let mut fetch = |request: &NexusRequest| mock.fetch(request);

        let error = reference()
            .acquire(
                &cache,
                &api_key(),
                Some(&grant()),
                CacheUse::Reuse,
                NOW,
                &mut fetch,
                |_url: &crate::acquisition::NexusDownloadUrl| -> Result<Cursor<Vec<u8>>> {
                    bail!("the CDN must not open after a metadata refusal")
                },
            )
            .unwrap_err();

        let message = format!("{error:#}");
        assert!(message.contains(expected), "{status}: {message}");
        assert_secret_free(&message);
        assert_cache_empty(&cache);
    }
}

#[test]
fn metadata_for_another_file_is_refused() {
    let mut metadata: serde_json::Value =
        serde_json::from_slice(&metadata_body("Mod.zip")).unwrap();
    metadata["file_id"] = json!(999);
    let mock = MockApi::new(serde_json::to_vec(&metadata).unwrap(), link_body(CDN_URL));
    let fetch = |request: &NexusRequest| mock.fetch(request);

    let error = reference().fetch_metadata(&api_key(), fetch).unwrap_err();

    let message = format!("{error:#}");
    assert!(message.contains("does not match"), "{message}");
}

#[test]
fn file_reference_validation_rejects_bad_identities() {
    assert!(NexusFileRef::new("Cyberpunk2077", 1, 1).is_err());
    assert!(NexusFileRef::new(DOMAIN, 0, 1).is_err());
    assert!(NexusFileRef::new(DOMAIN, 1, 0).is_err());
    assert!(NexusFileRef::new_with_domain(NexusGameDomain::new(DOMAIN).unwrap(), 1, 2).is_ok());
}

struct FailingBody(String);

impl std::io::Read for FailingBody {
    fn read(&mut self, _buffer: &mut [u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other(self.0.clone()))
    }
}

#[test]
fn identical_archives_keep_separate_cache_hits() {
    let dir = tempfile::tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    let body = b"same bytes".to_vec();

    let mock = MockApi::new(metadata_body("Mod.zip"), link_body(CDN_URL));
    let opened = Rc::new(RefCell::new(Vec::new()));
    let mut fetch = |request: &NexusRequest| mock.fetch(request);
    let first = reference()
        .acquire(
            &cache,
            &api_key(),
            None,
            CacheUse::Reuse,
            NOW,
            &mut fetch,
            open_recording(&opened, &body),
        )
        .unwrap();
    assert_eq!(first.origin, Origin::Download);

    let other = NexusFileRef::new(DOMAIN, 123, 457).unwrap();
    let mock = MockApi::new(metadata_body_for(123, 457, "Other.zip"), link_body(CDN_URL));
    let mut fetch = |request: &NexusRequest| mock.fetch(request);
    let second = other
        .acquire(
            &cache,
            &api_key(),
            None,
            CacheUse::Reuse,
            NOW,
            &mut fetch,
            open_recording(&opened, &body),
        )
        .unwrap();
    assert_eq!(second.origin, Origin::Download);
    assert_ne!(first.path, second.path);
    assert_eq!(cache.entries(None).unwrap().len(), 2);

    for (reference, file_name, stored_path) in [
        (reference(), "Mod.zip", &first.path),
        (other.clone(), "Other.zip", &second.path),
    ] {
        let file_id = reference.file_id();
        let mock = MockApi::new(
            metadata_body_for(123, file_id, file_name),
            link_body(CDN_URL),
        );
        let mut fetch = |request: &NexusRequest| mock.fetch(request);
        let reused = reference
            .acquire(
                &cache,
                &api_key(),
                None,
                CacheUse::Reuse,
                NOW,
                &mut fetch,
                |_url: &crate::acquisition::NexusDownloadUrl| -> Result<Cursor<Vec<u8>>> {
                    bail!("the CDN must not open on a reuse hit")
                },
            )
            .unwrap();
        assert_eq!(reused.origin, Origin::Cache, "file {file_id}");
        assert_eq!(&reused.path, stored_path, "file {file_id}");
        assert_eq!(reused.blake3, pin(&body), "file {file_id}");
    }
}

#[test]
fn cdn_open_error_with_signed_url_is_scrubbed() {
    let dir = tempfile::tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    let mock = MockApi::new(metadata_body("Mod.zip"), link_body(CDN_URL));
    let mut fetch = |request: &NexusRequest| mock.fetch(request);

    let error = reference()
        .acquire(
            &cache,
            &api_key(),
            None,
            CacheUse::Reuse,
            NOW,
            &mut fetch,
            |_url: &crate::acquisition::NexusDownloadUrl| -> Result<Cursor<Vec<u8>>> {
                Err(anyhow!("GET {CDN_URL} failed with apikey {API_KEY}"))
            },
        )
        .unwrap_err();

    let message = format!("{error:#}");
    assert!(message.contains("<redacted>"), "{message}");
    assert_secret_free(&message);
    assert_eq!(
        crate::error::code_of(&error),
        Some(crate::error::ErrorCode::DownloadFailed)
    );
    assert_cache_empty(&cache);
}

#[test]
fn cdn_body_error_with_signed_url_is_scrubbed() {
    let dir = tempfile::tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    let mock = MockApi::new(metadata_body("Mod.zip"), link_body(CDN_URL));
    let mut fetch = |request: &NexusRequest| mock.fetch(request);

    let error = reference()
        .acquire(
            &cache,
            &api_key(),
            None,
            CacheUse::Reuse,
            NOW,
            &mut fetch,
            |_url: &crate::acquisition::NexusDownloadUrl| -> Result<FailingBody> {
                Ok(FailingBody(format!("read failed: {CDN_URL}")))
            },
        )
        .unwrap_err();

    let message = format!("{error:#}");
    assert_secret_free(&message);
    assert_eq!(
        crate::error::code_of(&error),
        Some(crate::error::ErrorCode::DownloadFailed)
    );
    assert_cache_empty(&cache);
}

#[test]
fn api_error_with_grant_credentials_is_scrubbed() {
    let dir = tempfile::tempdir().unwrap();
    let cache = ArchiveCache::new(dir.path().join("cache"));
    let special = NexusDownloadGrant::new("grant key/with+special", EXPIRES).unwrap();
    let mut calls = 0;
    let mut fetch = |request: &NexusRequest| -> Result<(u16, Cursor<Vec<u8>>)> {
        calls += 1;
        if calls == 1 {
            Ok((200, Cursor::new(metadata_body("Mod.zip"))))
        } else {
            Err(anyhow!(
                "request failed: {} apikey={API_KEY}",
                request.url_for_transport()
            ))
        }
    };

    let error = reference()
        .acquire(
            &cache,
            &api_key(),
            Some(&special),
            CacheUse::Reuse,
            NOW,
            &mut fetch,
            |_url: &crate::acquisition::NexusDownloadUrl| -> Result<Cursor<Vec<u8>>> {
                bail!("the CDN must not open after an API failure")
            },
        )
        .unwrap_err();

    let message = format!("{error:#}");
    assert!(!message.contains(API_KEY), "{message}");
    assert!(!message.contains("grant key/with+special"), "{message}");
    assert!(
        !message.contains("grant%20key%2Fwith%2Bspecial"),
        "{message}"
    );
    assert!(!message.contains(&EXPIRES.to_string()), "{message}");
    assert_cache_empty(&cache);
}

#[test]
fn metadata_error_with_api_key_is_scrubbed() {
    let error = reference()
        .fetch_metadata(
            &api_key(),
            |request: &NexusRequest| -> Result<(u16, Cursor<Vec<u8>>)> {
                Err(anyhow!(
                    "failed {} with key {API_KEY}",
                    request.url_for_transport()
                ))
            },
        )
        .unwrap_err();

    let message = format!("{error:#}");
    assert_secret_free(&message);
    assert_eq!(
        crate::error::code_of(&error),
        Some(crate::error::ErrorCode::DownloadFailed)
    );
}

#[test]
fn secrets_stay_out_of_debug_output() {
    let texts = [
        format!("{:?}", api_key()),
        format!("{:?}", grant()),
        format!("{:?}", reference()),
    ];
    for text in &texts {
        assert_secret_free(text);
    }
    let request = reference().file_metadata_request(&api_key());
    assert_secret_free(&format!("{request:?}"));
}
