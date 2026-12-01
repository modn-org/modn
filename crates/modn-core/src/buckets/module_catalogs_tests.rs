use super::*;
use tempfile::TempDir;

const KNOWN: &str = r#"{"schema_version":1,"buckets":{
  "community":{"kind":"git","source":"https://example.invalid/community.git",
    "fingerprint":"0E250AD52A3BA2AA","description":"Community modules."},
  "plain":{"kind":"zip","source":"https://example.invalid/plain.zip",
    "fingerprint":"2A7E5A370638B878","description":"Mods only."}}}"#;

fn root(catalogs: Option<&str>) -> TempDir {
    let root = tempfile::tempdir().expect("root");
    fs::write(root.path().join("known-buckets.json"), KNOWN).expect("known");
    if let Some(catalogs) = catalogs {
        fs::write(root.path().join(MODULE_CATALOGS_FILE), catalogs).expect("catalogs");
    }
    root
}

fn error(catalogs: &str) -> String {
    format!(
        "{:#}",
        read(root(Some(catalogs)).path()).expect_err("refused")
    )
}

#[test]
fn an_absent_file_lists_no_catalogs() {
    assert!(read(root(None).path()).expect("absent").is_empty());
}

#[test]
fn a_catalog_joins_its_known_bucket_entry() {
    let root = root(Some(
        r#"{"schema_version":1,"catalogs":{"community":{"games":["stardew","balatro"]}}}"#,
    ));

    let catalogs = read(root.path()).expect("valid");

    assert_eq!(catalogs.len(), 1);
    assert_eq!(catalogs[0].bucket.name, "community");
    assert_eq!(
        catalogs[0].bucket.fingerprint.to_string(),
        "0E250AD52A3BA2AA"
    );
    assert_eq!(catalogs[0].games, ["balatro", "stardew"]);
}

#[test]
fn an_unlisted_bucket_or_bad_games_are_refused() {
    let unknown = error(r#"{"schema_version":1,"catalogs":{"other":{"games":["balatro"]}}}"#);
    assert!(
        unknown.contains("\"other\" is not listed in known-buckets.json"),
        "{unknown}"
    );
    for games in [r"[]", r#"["balatro","balatro"]"#, r#"["Bad Id"]"#] {
        let text =
            format!(r#"{{"schema_version":1,"catalogs":{{"community":{{"games":{games}}}}}}}"#);
        assert!(error(&text).contains("unique game IDs"), "{games}");
    }
    assert!(error(r#"{"schema_version":2,"catalogs":{}}"#).contains("schema_version 2"));
    assert!(read(root(Some(r#"{"schema_version":1,"catalogs":{},"extra":1}"#)).path()).is_err());
}
