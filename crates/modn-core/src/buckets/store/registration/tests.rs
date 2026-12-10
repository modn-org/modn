use super::*;
use crate::manager_roots::ManagerRoots;

fn registration(path: &str) -> Registration {
    Registration::local(PathBuf::from(path))
}

/// Minimal valid stored Git and ZIP revisions for corrupt-file fixtures.
const GIT: &str = r#"{"source":{"remote":"https://example.com/community.git","reference":"main"},"commit":"0123"}"#;
const ZIP: &str = r#"{"source":{"url":"https://example.com/community.zip"},"digest":"0123","signer":{"key_id":"0123456789ABCDEF","public_key":"unused"}}"#;
const DIGEST: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn store_with_registration(body: &str) -> (tempfile::TempDir, BucketStore) {
    let directory = tempfile::tempdir().expect("fixture");
    let registry = directory.path().join("buckets/registrations");
    std::fs::create_dir_all(&registry).expect("registry");
    std::fs::write(registry.join("community.json"), body).expect("registration");
    let store = BucketStore::new(&ManagerRoots::new(directory.path(), None));
    (directory, store)
}

#[test]
fn a_registration_that_names_both_catalog_kinds_is_rejected() {
    let (_directory, store) = store_with_registration(&format!(
        r#"{{"path":"catalogs/community","git":{GIT},"zip":{ZIP}}}"#
    ));

    let error = store.registrations().expect_err("two catalog kinds");

    let error = format!("{error:#}");
    assert!(error.contains("both a Git and a ZIP catalog"), "{error}");
}

#[test]
fn a_local_folder_registration_with_catalog_metadata_is_rejected() {
    for (field, value, expected) in [
        (
            "module_trust",
            r#"{"signer_key_id":"0123456789ABCDEF"}"#,
            "cannot record module trust",
        ),
        ("mirrors", "[]", "cannot list catalog mirrors"),
        (
            "accepted",
            &format!(r#"{{"sequence":1,"digest":"{DIGEST}"}}"#),
            "cannot accept a catalog sequence",
        ),
    ] {
        let (_directory, store) = store_with_registration(&format!(
            r#"{{"path":"catalogs/community","{field}":{value}}}"#
        ));

        let error = store
            .registrations()
            .expect_err("catalog metadata on a local folder");

        let error = format!("{error:#}");
        assert!(error.contains(expected), "{field}: {error}");
    }
}

#[test]
fn a_write_refuses_a_local_folder_registration_with_catalog_mirrors() {
    let directory = tempfile::tempdir().expect("fixture");
    let store = BucketStore::new(&ManagerRoots::new(directory.path(), None));
    let invalid = Registration {
        path: PathBuf::from("catalogs/community"),
        git: None,
        zip: None,
        module_trust: None,
        mirrors: Some(Vec::new()),
        accepted: None,
    };

    let error = store
        .write_registration("community", &invalid)
        .expect_err("invalid registration")
        .to_string();

    assert!(error.contains("cannot list catalog mirrors"), "{error}");
    assert!(!directory
        .path()
        .join("buckets/registrations/community.json")
        .exists());
}

#[test]
fn an_oversized_registration_leaves_the_stored_file_unchanged() {
    let directory = tempfile::tempdir().expect("fixture");
    let store = BucketStore::new(&ManagerRoots::new(directory.path(), None));
    store
        .write_registration("community", &registration("first"))
        .expect("initial registration");
    let path = directory
        .path()
        .join("buckets/registrations/community.json");
    let before = std::fs::read(&path).expect("stored registration");

    let error = store
        .write_registration("community", &registration(&"x".repeat(40_000)))
        .expect_err("oversized registration")
        .to_string();

    assert!(error.contains("exceeds size limit"), "{error}");
    assert_eq!(std::fs::read(&path).expect("stored registration"), before);
}
