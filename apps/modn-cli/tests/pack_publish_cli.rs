//! `modn pack publish` signs a pack and uploads it as a GitHub release, and
//! `modn pack import github:<owner>/<repo>@<tag>` installs it only after the
//! signature check and the trust-on-first-use signer check pass.

#[path = "support/catalog.rs"]
mod catalog;
#[path = "support/github_mock.rs"]
mod github_mock;
#[path = "support/main_bucket.rs"]
mod main_bucket;
#[path = "support/pack_publish.rs"]
mod pack_publish;

use catalog::error;
use pack_publish::{
    import, install_base, keygen, managed, publish, replace_asset, setup, uninstall_base,
};
use serde_json::Value;

#[test]
fn a_published_pack_imports_with_its_uploaded_archive_and_records_the_signer() {
    let setup = setup();
    let key = keygen(&setup, "author");
    install_base(&setup);

    let refused = publish(&setup, &key, "v1", &[]);
    assert!(!refused.status.success());
    assert!(error(&refused).contains("--yes"), "{}", error(&refused));
    assert!(setup.mock.assets("o/r@v1").is_empty());

    let output = publish(&setup, &key, "v1", &["--yes"]);
    assert!(output.status.success(), "{}", error(&output));
    let published: Value = serde_json::from_slice(&output.stdout).expect("JSON");
    assert_eq!(published["reference"], "github:o/r@v1");
    assert_eq!(published["uploaded"][0], "base-1.0.zip");
    assert_eq!(
        setup.mock.assets("o/r@v1"),
        ["base-1.0.zip", "pack.json", "pack.json.minisig", "pack.pub"]
    );
    assert!(setup
        .mock
        .authorizations
        .lock()
        .expect("authorizations")
        .iter()
        .all(|value| value == "Bearer test-token"));

    uninstall_base(&setup);
    let imported = import(&setup, "v1", &[]);
    assert!(imported.status.success(), "{}", error(&imported));
    assert!(
        error(&imported).contains("first use"),
        "{}",
        error(&imported)
    );
    assert_eq!(managed(&setup), 1);

    uninstall_base(&setup);
    let again = import(&setup, "v1", &[]);
    assert!(again.status.success(), "{}", error(&again));
    assert!(!error(&again).contains("first use"), "{}", error(&again));
}

#[test]
fn a_tampered_or_unsigned_pack_is_refused_without_changes() {
    let setup = setup();
    let key = keygen(&setup, "author");
    install_base(&setup);
    let output = publish(&setup, &key, "v1", &["--yes"]);
    assert!(output.status.success(), "{}", error(&output));
    uninstall_base(&setup);

    let pack = setup.mock.releases.lock().expect("releases")["o/r@v1"]["pack.json"].clone();
    let mut tampered = String::from_utf8(pack.clone()).expect("UTF-8");
    tampered = tampered.replace("\"1.0\"", "\"1.1\"");
    replace_asset(&setup, "o/r@v1", "pack.json", Some(tampered.into_bytes()));
    let refused = import(&setup, "v1", &[]);
    assert!(!refused.status.success());
    assert!(
        error(&refused).contains("PACK_SIGNATURE_INVALID"),
        "{}",
        error(&refused)
    );

    replace_asset(&setup, "o/r@v1", "pack.json", Some(pack));
    replace_asset(&setup, "o/r@v1", "pack.json.minisig", None);
    let unsigned = import(&setup, "v1", &[]);
    assert!(!unsigned.status.success());
    assert!(
        error(&unsigned).contains("--allow-unsigned"),
        "{}",
        error(&unsigned)
    );
    assert_eq!(managed(&setup), 0);

    let allowed = import(&setup, "v1", &["--allow-unsigned"]);
    assert!(allowed.status.success(), "{}", error(&allowed));
    assert_eq!(managed(&setup), 1);
}

#[test]
fn a_changed_signer_for_a_repository_is_refused() {
    let setup = setup();
    let first = keygen(&setup, "first");
    let second = keygen(&setup, "second");
    install_base(&setup);
    for (key, tag) in [(&first, "v1"), (&second, "v2")] {
        let output = publish(&setup, key, tag, &["--yes"]);
        assert!(output.status.success(), "{}", error(&output));
    }
    uninstall_base(&setup);
    let trusted = import(&setup, "v1", &[]);
    assert!(trusted.status.success(), "{}", error(&trusted));
    uninstall_base(&setup);

    let refused = import(&setup, "v2", &[]);
    assert!(!refused.status.success());
    assert!(
        error(&refused).contains("PACK_SIGNATURE_INVALID") && error(&refused).contains("changed"),
        "{}",
        error(&refused)
    );
    assert_eq!(managed(&setup), 0);
}

#[test]
fn reference_origins_still_uploads_a_manual_only_package() {
    let setup = setup();
    let key = keygen(&setup, "author");
    install_base(&setup);
    let output = publish(&setup, &key, "v1", &["--reference-origins", "--yes"]);
    assert!(output.status.success(), "{}", error(&output));
    let published: Value = serde_json::from_slice(&output.stdout).expect("JSON");
    assert_eq!(
        published["uploaded"][0], "base-1.0.zip",
        "a manual-only package is always uploaded"
    );
}
