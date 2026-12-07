use crate::buckets::{CatalogSigner, TrustedModuleSource};

fn signer(key_id: &str, previous: &[&str], revoked: &[&str]) -> CatalogSigner {
    CatalogSigner {
        key_id: key_id.to_owned(),
        public_key: String::new(),
        revocation_key_id: None,
        revocation_public_key: None,
        previous_signers: previous.iter().map(|key| (*key).to_owned()).collect(),
        revoked_signers: revoked.iter().map(|key| (*key).to_owned()).collect(),
        applied_rotation: None,
        applied_revocation: None,
        applied_key_statements: Vec::new(),
    }
}

#[test]
fn a_pin_that_lists_its_own_key_as_retired_is_invalid() {
    let key_id = "AAAAAAAAAAAAAAAA";
    for pin in [
        signer(key_id, &[], &[key_id]),
        signer(key_id, &[key_id], &[]),
    ] {
        let error = pin.validate().expect_err("a pin cannot retire itself");
        assert!(error.to_string().contains(key_id), "{error}");
        assert!(
            serde_json::from_value::<CatalogSigner>(
                serde_json::to_value(&pin).expect("signer JSON")
            )
            .is_err(),
            "loading a self-retired pin must fail"
        );
    }
}

#[test]
fn a_revoked_key_never_authorizes_a_release() {
    let current = "AAAAAAAAAAAAAAAA";
    let retired = "BBBBBBBBBBBBBBBB";
    let both = signer(current, &[retired], &[retired]);
    assert!(
        both.validate().is_err(),
        "one key cannot be both rotated away and revoked"
    );
    let previous = TrustedModuleSource {
        bucket: "community".to_owned(),
        signer_key_id: current.to_owned(),
        previous_signers: vec![retired.to_owned()],
        revoked_signers: vec![retired.to_owned()],
    };
    assert!(!previous.authorizes(retired));
    let revoked_current = TrustedModuleSource {
        bucket: "community".to_owned(),
        signer_key_id: current.to_owned(),
        previous_signers: Vec::new(),
        revoked_signers: vec![current.to_owned()],
    };
    assert!(
        !revoked_current.authorizes(current),
        "a revoked current key fails closed"
    );
}
