use super::{PackTrust, SignerCheck};
use crate::buckets::verify_signed_bytes;
use crate::buckets::CatalogPublicKey;
use crate::manager_roots::ManagerRoots;
use minisign::KeyPair;
use std::io::Cursor;

fn public(key: &KeyPair) -> String {
    key.pk.to_box().expect("key box").into_string()
}

#[test]
fn the_first_signer_of_a_repository_is_kept() {
    let data = tempfile::tempdir().expect("data");
    let trust = PackTrust::new(&ManagerRoots::new(data.path(), None));
    let first = KeyPair::generate_unencrypted_keypair().expect("key");
    let other = KeyPair::generate_unencrypted_keypair().expect("key");
    assert_eq!(
        trust
            .check_signer("ann/pack", &public(&first))
            .expect("record"),
        SignerCheck::Recorded
    );
    assert_eq!(
        trust
            .check_signer("ann/pack", &public(&first))
            .expect("known"),
        SignerCheck::Known
    );
    let error = trust
        .check_signer("ann/pack", &public(&other))
        .expect_err("changed signer");
    assert!(format!("{error:#}").contains("changed"), "{error:#}");
    assert_eq!(
        trust
            .check_signer("bob/pack", &public(&other))
            .expect("other repo"),
        SignerCheck::Recorded
    );
    assert!(trust.check_signer("bob/pack", "not a key").is_err());
}

#[test]
fn a_redistribution_confirmation_is_remembered_per_repository() {
    let data = tempfile::tempdir().expect("data");
    let trust = PackTrust::new(&ManagerRoots::new(data.path(), None));
    assert!(!trust.redistribution_confirmed("ann/pack").expect("read"));
    trust.confirm_redistribution("ann/pack").expect("confirm");
    assert!(trust.redistribution_confirmed("ann/pack").expect("read"));
    assert!(!trust.redistribution_confirmed("bob/pack").expect("read"));
}

#[test]
fn a_signature_covers_exactly_the_signed_bytes() {
    let key = KeyPair::generate_unencrypted_keypair().expect("key");
    let signature = minisign::sign(Some(&key.pk), &key.sk, Cursor::new(b"pack"), None, None)
        .expect("sign")
        .into_string();
    let parsed = CatalogPublicKey::parse(&public(&key)).expect("public key");
    verify_signed_bytes(&parsed, b"pack", &signature).expect("valid");
    assert!(verify_signed_bytes(&parsed, b"pack!", &signature).is_err());
    let other = KeyPair::generate_unencrypted_keypair().expect("key");
    let other = CatalogPublicKey::parse(&public(&other)).expect("public key");
    assert!(verify_signed_bytes(&other, b"pack", &signature).is_err());
}
