#[path = "support/catalog_git.rs"]
mod catalog_git;
#[path = "support/catalog_sync.rs"]
mod catalog_sync;
#[path = "support/main_bucket.rs"]
mod main_bucket;

use catalog_sync::SyncGit;
use minisign::KeyPair;
use modn_core::buckets::{
    BucketStore, CatalogExpectation, CatalogHost, CatalogPublicKey, CatalogRevision,
    CatalogSyncRequest, CatalogSyncSource, FollowedCatalog, ZipCatalogSource,
};
use modn_core::error::{code_of, ErrorCode};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;

struct KeyFixture {
    pair: KeyPair,
    public_text: String,
    key: CatalogPublicKey,
}

impl KeyFixture {
    fn generate() -> Self {
        let pair = KeyPair::generate_unencrypted_keypair().expect("keypair");
        let public_text = pair.pk.to_box().expect("public key").into_string();
        let key = CatalogPublicKey::parse(&public_text).expect("catalog key");
        Self {
            pair,
            public_text,
            key,
        }
    }
}

fn build_signed_zip(signer: &KeyFixture, name: &str, zip_path: &Path) {
    let dir = tempfile::tempdir().expect("catalog dir");
    fs::write(
        dir.path().join("bucket.json"),
        format!(r#"{{"schema_version":2,"name":"{name}","title":"Community"}}"#),
    )
    .expect("bucket metadata");
    fs::create_dir_all(dir.path().join("mods/test-game")).expect("mods dir");
    fs::write(
        dir.path().join("mods/test-game/mod.json"),
        catalog_git::package(),
    )
    .expect("package");
    catalog_git::write_signature(dir.path(), &signer.pair, &signer.public_text);

    let mut entries = Vec::new();
    collect_files(dir.path(), dir.path(), &mut entries);
    entries.sort();
    let mut writer = zip::ZipWriter::new(File::create(zip_path).expect("zip"));
    for (entry_name, bytes) in entries {
        writer
            .start_file(entry_name, zip::write::SimpleFileOptions::default())
            .expect("zip entry");
        writer.write_all(&bytes).expect("zip bytes");
    }
    writer.finish().expect("finish zip");
}

fn collect_files(root: &Path, current: &Path, output: &mut Vec<(String, Vec<u8>)>) {
    for entry in fs::read_dir(current).expect("read dir") {
        let entry = entry.expect("dir entry");
        let path = entry.path();
        if path.is_dir() {
            collect_files(root, &path, output);
        } else {
            let relative = path
                .strip_prefix(root)
                .expect("relative")
                .to_string_lossy()
                .replace('\\', "/");
            output.push((relative, fs::read(&path).expect("read file")));
        }
    }
}

fn open_local_zip(source: &ZipCatalogSource) -> anyhow::Result<Box<dyn Read>> {
    Ok(Box::new(File::open(&source.url)?))
}

#[test]
fn failed_initial_followed_sync_leaves_no_orphan_followed_file() {
    main_bucket::seeded_roots(|roots| {
        let state = tempfile::tempdir().expect("state");
        let profile = state.path().join("profile");
        let store = BucketStore::new(&main_bucket::roots_with_profile(roots.data(), &profile));
        let signer_a = KeyFixture::generate();
        let signer_b = KeyFixture::generate();
        let zip_path = state.path().join("community.zip");
        build_signed_zip(&signer_a, "community", &zip_path);

        let expected = CatalogExpectation::FollowedKey {
            key: signer_b.key.clone(),
            digest: None,
        };
        let followed = FollowedCatalog::new(signer_b.key.clone());
        let source = ZipCatalogSource::new(zip_path.to_string_lossy().into_owned());
        let error = store
            .sync(
                "community",
                &CatalogSyncRequest::new(
                    CatalogSyncSource::Host(&CatalogHost::from(&source)),
                    Some(&expected),
                    Some(&followed),
                ),
                open_local_zip,
            )
            .expect_err("wrong signer key must fail");
        assert_eq!(code_of(&error), Some(ErrorCode::BucketFingerprintMismatch));
        assert!(store
            .followed_catalog("community")
            .expect("followed read")
            .is_none());
        assert!(!profile.join("buckets/followed/community.json").exists());
    });
}

#[test]
fn orphan_followed_file_can_be_removed_or_replaced_by_fresh_follow() {
    main_bucket::seeded_roots(|roots| {
        let state = tempfile::tempdir().expect("state");
        let profile = state.path().join("profile");
        let store = BucketStore::new(&main_bucket::roots_with_profile(roots.data(), &profile));
        let signer_a = KeyFixture::generate();
        let signer_b = KeyFixture::generate();

        store
            .save_followed_catalog("community", &FollowedCatalog::new(signer_a.key.clone()))
            .expect("write orphan followed file");
        assert!(profile.join("buckets/followed/community.json").is_file());

        store
            .remove("community")
            .expect("removing unregistered bucket clears orphan followed file");
        assert!(!profile.join("buckets/followed/community.json").exists());

        store
            .save_followed_catalog("community", &FollowedCatalog::new(signer_a.key.clone()))
            .expect("write orphan followed file again");
        let zip_path = state.path().join("community.zip");
        build_signed_zip(&signer_b, "community", &zip_path);
        let expected = CatalogExpectation::FollowedKey {
            key: signer_b.key.clone(),
            digest: None,
        };
        let followed = FollowedCatalog::new(signer_b.key.clone());
        let source = ZipCatalogSource::new(zip_path.to_string_lossy().into_owned());
        store
            .sync(
                "community",
                &CatalogSyncRequest::new(
                    CatalogSyncSource::Host(&CatalogHost::from(&source)),
                    Some(&expected),
                    Some(&followed),
                ),
                open_local_zip,
            )
            .expect("fresh followed sync replaces orphan followed file");
        let stored = store
            .followed_catalog("community")
            .expect("read replaced followed")
            .expect("stored followed");
        assert_eq!(stored.key, signer_b.key);
    });
}

#[test]
fn registered_followed_bucket_refuses_conflicting_expectation() {
    main_bucket::seeded_roots(|roots| {
        let state = tempfile::tempdir().expect("state");
        let profile = state.path().join("profile");
        let store = BucketStore::new(&main_bucket::roots_with_profile(roots.data(), &profile));
        let signer_a = KeyFixture::generate();
        let signer_b = KeyFixture::generate();
        let zip_path = state.path().join("community.zip");
        build_signed_zip(&signer_a, "community", &zip_path);

        let expected_a = CatalogExpectation::FollowedKey {
            key: signer_a.key.clone(),
            digest: None,
        };
        let followed_a = FollowedCatalog::new(signer_a.key.clone());
        let source = ZipCatalogSource::new(zip_path.to_string_lossy().into_owned());
        store
            .sync(
                "community",
                &CatalogSyncRequest::new(
                    CatalogSyncSource::Host(&CatalogHost::from(&source)),
                    Some(&expected_a),
                    Some(&followed_a),
                ),
                open_local_zip,
            )
            .expect("initial followed sync");

        let wrong_follow = CatalogExpectation::FollowedKey {
            key: signer_b.key.clone(),
            digest: None,
        };
        let error = store
            .sync(
                "community",
                &CatalogSyncRequest::new(CatalogSyncSource::Registered, Some(&wrong_follow), None),
                open_local_zip,
            )
            .expect_err("conflicting FollowedKey must refuse");
        assert_eq!(code_of(&error), Some(ErrorCode::BucketFingerprintMismatch));

        let wrong_known = CatalogExpectation::KnownFingerprint(signer_b.key.key_id());
        let error = store
            .sync(
                "community",
                &CatalogSyncRequest::new(CatalogSyncSource::Registered, Some(&wrong_known), None),
                open_local_zip,
            )
            .expect_err("conflicting KnownFingerprint must refuse");
        assert_eq!(code_of(&error), Some(ErrorCode::BucketFingerprintMismatch));
    });
}

#[test]
fn git_sync_refuses_to_overwrite_existing_zip_or_local_bucket() {
    main_bucket::seeded_roots(|roots| {
        let state = tempfile::tempdir().expect("state");
        let profile = state.path().join("profile");
        let store = BucketStore::new(&main_bucket::roots_with_profile(roots.data(), &profile));
        let signer = KeyFixture::generate();
        let zip_path = state.path().join("community.zip");
        build_signed_zip(&signer, "community", &zip_path);
        let zip_source = ZipCatalogSource::new(zip_path.to_string_lossy().into_owned());
        store
            .sync(
                "community",
                &CatalogSyncRequest::new(
                    CatalogSyncSource::Host(&CatalogHost::from(&zip_source)),
                    None,
                    None,
                ),
                open_local_zip,
            )
            .expect("register zip bucket");

        let remote = catalog_git::signed_remote(|_| {});
        let error = store
            .sync_git("community", Some(remote.source()))
            .expect_err("git sync must not overwrite existing zip bucket");
        assert!(
            error.to_string().contains("is not a Git catalog"),
            "{error:#}"
        );
        assert!(matches!(
            store.catalog_revision("community").expect("revision"),
            Some(CatalogRevision::Zip(_))
        ));

        let local_dir = state.path().join("local-bucket");
        fs::create_dir_all(local_dir.join("mods/test-game")).expect("local mods");
        fs::write(
            local_dir.join("bucket.json"),
            r#"{"schema_version":2,"name":"local","title":"Local"}"#,
        )
        .expect("local bucket metadata");
        fs::write(
            local_dir.join("mods/test-game/mod.json"),
            catalog_git::package(),
        )
        .expect("local package");
        store
            .add("local", &local_dir)
            .expect("register local bucket");

        let error = store
            .sync_git("local", Some(remote.source()))
            .expect_err("git sync must not overwrite existing local bucket");
        assert!(
            error.to_string().contains("is not a Git catalog"),
            "{error:#}"
        );
        assert!(store.catalog_revision("local").expect("git").is_none());
    });
}

#[test]
fn sync_following_refuses_mismatched_expectation_and_followed_key() {
    main_bucket::seeded_roots(|roots| {
        let state = tempfile::tempdir().expect("state");
        let profile = state.path().join("profile");
        let store = BucketStore::new(&main_bucket::roots_with_profile(roots.data(), &profile));
        let signer_a = KeyFixture::generate();
        let signer_b = KeyFixture::generate();
        let zip_path = state.path().join("community.zip");
        build_signed_zip(&signer_a, "community", &zip_path);
        let source = ZipCatalogSource::new(zip_path.to_string_lossy().into_owned());

        let expected_a = CatalogExpectation::FollowedKey {
            key: signer_a.key.clone(),
            digest: None,
        };
        let mismatched_follow = FollowedCatalog::new(signer_b.key.clone());
        let error = store
            .sync(
                "community",
                &CatalogSyncRequest::new(
                    CatalogSyncSource::Host(&CatalogHost::from(&source)),
                    Some(&expected_a),
                    Some(&mismatched_follow),
                ),
                open_local_zip,
            )
            .expect_err("mismatched FollowedKey and followed state must refuse");
        assert_eq!(code_of(&error), Some(ErrorCode::BucketFingerprintMismatch));
        assert!(store
            .followed_catalog("community")
            .expect("followed")
            .is_none());
        assert!(!profile.join("buckets/followed/community.json").exists());
        assert!(store.catalog_revision("community").expect("zip").is_none());

        let known_a = CatalogExpectation::KnownFingerprint(signer_a.key.key_id());
        let follow_a = FollowedCatalog::new(signer_a.key.clone());
        let error = store
            .sync(
                "community",
                &CatalogSyncRequest::new(
                    CatalogSyncSource::Host(&CatalogHost::from(&source)),
                    Some(&known_a),
                    Some(&follow_a),
                ),
                open_local_zip,
            )
            .expect_err("KnownFingerprint expectation with followed state must refuse");
        assert_eq!(code_of(&error), Some(ErrorCode::BucketFingerprintMismatch));
        assert!(store
            .followed_catalog("community")
            .expect("followed")
            .is_none());
        assert!(store.catalog_revision("community").expect("zip").is_none());
    });
}
