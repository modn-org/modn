use super::*;
use serde_json::json;

#[test]
fn a_path_and_a_capture_group_extract_the_version() {
    let release = json!({
        "tag_name": "release-7",
        "name": "My Mod 2.4.1 (stable)",
        "assets": [{"name": "Mod-2.4.1.zip", "size": 10}]
    });
    let rule = VersionRule::new(Some("$.name"), Some(r"(\d+\.\d+\.\d+)"));
    assert_eq!(
        rule.extract(&release, "tag_name").expect("version"),
        "2.4.1"
    );
    let whole = VersionRule::new(Some("assets[0].name"), Some(r"\d+\.\d+\.\d+"));
    assert_eq!(
        whole.extract(&release, "tag_name").expect("version"),
        "2.4.1"
    );
    let number = VersionRule::new(Some("assets[0].size"), None);
    assert_eq!(number.extract(&release, "tag_name").expect("version"), "10");
    let default = VersionRule::new(None, Some(r"release-(\d+)"));
    assert_eq!(default.extract(&release, "tag_name").expect("version"), "7");
}

#[test]
fn an_unmatched_rule_fails_without_a_version() {
    let release = json!({"tag_name": "v1", "assets": [], "draft": false});
    for (path, regex, expected) in [
        (Some("name"), None, "missing"),
        (Some("assets[3]"), None, "missing"),
        (Some("draft"), None, "not a string"),
        (None, Some(r"(\d+)\.(\d+)"), "at most one capture group"),
        (None, Some(r"beta-(\d+)"), "does not match"),
        (None, Some(r"v(x*)1"), "empty"),
    ] {
        let error = format!(
            "{:#}",
            VersionRule::new(path, regex)
                .extract(&release, "tag_name")
                .unwrap_err()
        );
        assert!(error.contains(expected), "{path:?} {regex:?}: {error}");
    }
}

#[test]
fn malformed_paths_and_expressions_are_refused() {
    for path in ["", "$.", "a..b", "a[", "a[x]", "a[]", "[0]", "a b", "a.$"] {
        assert!(validate_version_path(path).is_err(), "{path:?}");
    }
    for path in ["$", "$.name", "name", "assets[0].name", "a-b.c_d[1][2]"] {
        validate_version_path(path).expect(path);
    }
    let long = "a".repeat(201);
    for pattern in ["", "(", "(a)(b)", long.as_str()] {
        assert!(validate_version_regex(pattern).is_err(), "{pattern:?}");
    }
    validate_version_regex(r"v?(\d+(?:\.\d+)*)").expect("one group");
}
