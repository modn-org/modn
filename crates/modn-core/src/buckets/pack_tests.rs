use super::*;

const PIN: &str = "0000000000000000000000000000000000000000000000000000000000000000";

fn entry(mod_id: &str) -> PackPackage {
    PackPackage::new("main".into(), mod_id.into(), "1.0".into(), PIN.into())
}

#[test]
fn a_pack_round_trips_sorted_by_bucket_and_mod() {
    let pack = Pack::new("test-game".into(), vec![entry("zeta"), entry("alpha")]).expect("pack");
    assert_eq!(pack.packages[0].mod_id, "alpha");
    let text = pack.to_json().expect("JSON");
    assert!(text.contains("\"mod\": \"alpha\""), "{text}");
    assert_eq!(Pack::parse(text.as_bytes()).expect("parse"), pack);
}

#[test]
fn untrusted_packs_are_refused() {
    let valid = Pack::new("test-game".into(), vec![entry("alpha")]).expect("pack");
    let refusals = [
        (
            r#"{"schema_version":2,"game":"g","packages":[]}"#.to_owned(),
            "schema_version",
        ),
        (
            valid
                .to_json()
                .expect("JSON")
                .replace("\"game\"", "\"extra\": 1, \"game\""),
            "malformed",
        ),
        (valid.to_json().expect("JSON").replace(PIN, "ABC"), "BLAKE3"),
        (
            valid
                .to_json()
                .expect("JSON")
                .replace("\"alpha\"", "\"../alpha\""),
            "invalid mod ID",
        ),
        (
            r#"{"schema_version":1,"game":"g","packages":[]}"#.to_owned(),
            "no packages",
        ),
    ];
    for (text, expected) in refusals {
        let error = format!("{:#}", Pack::parse(text.as_bytes()).expect_err(&text));
        assert!(error.contains(expected), "{expected}: {error}");
    }
    let twice = Pack {
        packages: vec![entry("alpha"), entry("alpha")],
        ..valid
    };
    let text = serde_json::to_string(&twice).expect("JSON");
    let error = format!("{:#}", Pack::parse(text.as_bytes()).expect_err("twice"));
    assert!(error.contains("twice"), "{error}");
    let large = vec![b' '; MAX_PACK_BYTES + 1];
    assert!(Pack::parse(&large).is_err());
}

#[test]
fn a_pack_module_round_trips_and_refuses_an_unsafe_entrypoint() {
    let pack = Pack::new("test-game".into(), vec![entry("alpha")])
        .expect("pack")
        .with_module(PackModule::new(
            "0.2.0".into(),
            PIN.into(),
            "main.lua".into(),
        ))
        .expect("module");
    let text = pack.to_json().expect("JSON");
    assert_eq!(Pack::parse(text.as_bytes()).expect("parse"), pack);
    assert_eq!(
        pack.module
            .as_ref()
            .map(PackModule::script_asset)
            .as_deref(),
        Some("module-main.lua")
    );
    for entrypoint in ["../main.lua", "main.txt", "sub/main.lua"] {
        let refused = Pack::new("test-game".into(), vec![entry("alpha")])
            .expect("pack")
            .with_module(PackModule::new(
                "0.2.0".into(),
                PIN.into(),
                entrypoint.into(),
            ));
        assert!(refused.is_err(), "{entrypoint}");
    }
}
