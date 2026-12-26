use super::fixtures::no_zip;
use super::{CatalogSyncRequest, CatalogSyncSource};
use crate::buckets::{
    BucketStore, CatalogHost, CatalogPublicKey, CatalogRevision, CatalogSigner, FollowedCatalog,
};
use crate::manager_roots::ManagerRoots;
use minisign::KeyPair;
use serde_json::json;
use std::fs;

fn signer() -> CatalogSigner {
    serde_json::from_value(json!({"key_id": "0123456789ABCDEF", "public_key": "unused"}))
        .expect("signer")
}

#[test]
fn a_revision_serializes_the_fields_of_its_source_kind() {
    let signer_json = serde_json::to_value(signer()).expect("signer json");
    for (host, expected) in [
        (
            CatalogHost::git("https://example.com/c.git".to_owned(), "main".to_owned()),
            json!({
                "source": {"remote": "https://example.com/c.git", "reference": "main"},
                "commit": "0123",
                "signer": signer_json,
            }),
        ),
        (
            CatalogHost::zip("https://example.com/c.zip".to_owned()),
            json!({
                "source": {"url": "https://example.com/c.zip"},
                "digest": "0123",
                "signer": signer_json,
            }),
        ),
    ] {
        let revision = CatalogRevision::new(&host, "0123".to_owned(), signer());

        let value = serde_json::to_value(&revision).expect("revision json");
        assert_eq!(value, expected);
        assert_eq!(value[revision.id_field()], revision.id());
        assert_eq!(revision.host(), host);
    }
}

#[test]
fn followed_state_and_record_hosts_need_a_signer_expectation() {
    let state = tempfile::tempdir().expect("state");
    let store = BucketStore::new(&ManagerRoots::new(state.path(), None));
    let hosts = [CatalogHost::zip("https://example.com/c.zip".to_owned())];
    let pair = KeyPair::generate_unencrypted_keypair().expect("key pair");
    let public = pair.pk.to_box().expect("public key").into_string();
    let followed = FollowedCatalog::new(CatalogPublicKey::parse(&public).expect("catalog key"));

    for request in [
        CatalogSyncRequest::new(CatalogSyncSource::RecordHosts(&hosts), None, None),
        CatalogSyncRequest::new(CatalogSyncSource::Host(&hosts[0]), None, Some(&followed)),
    ] {
        let error = store
            .sync("community", &request, no_zip)
            .expect_err("no expectation");

        assert_eq!(
            error.to_string(),
            "a followed catalog sync needs a signer key expectation"
        );
    }
    assert!(!state.path().join("buckets").exists());
}

#[test]
fn a_registered_sync_refuses_unregistered_and_local_buckets() {
    let state = tempfile::tempdir().expect("state");
    let store = BucketStore::new(&ManagerRoots::new(state.path(), None));
    let registry = state.path().join("buckets/registrations");
    fs::create_dir_all(&registry).expect("registry");
    fs::write(registry.join("local.json"), r#"{"path":"local"}"#).expect("registration");

    for (name, expected) in [
        ("community", "provide a source for registration"),
        ("local", "bucket local is not a signed catalog"),
        ("main", "invalid or reserved catalog name"),
    ] {
        let error = store
            .sync(name, &CatalogSyncRequest::default(), no_zip)
            .expect_err(name)
            .to_string();
        assert!(error.starts_with(expected), "{name}: {error}");
    }
    assert!(store
        .catalog_revision("local")
        .expect("local bucket")
        .is_none());
}
