use super::Checkver;
use crate::buckets::PackageManifest;
use anyhow::{Context, Result};
use serde_json::{json, Value};

fn parse(checkver: Value) -> Result<PackageManifest> {
    let mut manifest = json!({
        "schema_version": 2,
        "id": "top",
        "game": "test-game",
        "name": "Top",
        "version": "1.0",
        "archive_format": "zip",
        "blake3": "0".repeat(64),
        "sources": [{"kind": "manual", "filename": "top.zip"}]
    });
    manifest["checkver"] = checkver;
    serde_json::from_value(manifest).with_context(|| "package test-game/top")
}

fn validate(checkver: Value) -> Result<()> {
    parse(checkver)?.validate("test-game", "top")
}

#[test]
fn checkver_git_tag_and_version_rules_parse_validate_and_round_trip() {
    let tag = parse(json!({
        "kind": "git-tag",
        "repository": "owner/repo",
        "tag_pattern": "release-*",
        "version_regex": "release-(.+)"
    }))
    .expect("valid git-tag checkver");
    assert!(matches!(
        tag.checkver,
        Some(Checkver::GitTag {
            ref tag_pattern,
            prerelease: false,
            version_regex: Some(ref regex),
            ..
        }) if tag_pattern == "release-*" && regex == "release-(.+)"
    ));
    tag.validate("test-game", "top").expect("valid git-tag");
    let serialized = serde_json::to_value(&tag).expect("serialize");
    assert!(serialized["checkver"].get("prerelease").is_none());

    for checkver in [
        json!({"kind": "github-release", "repository": "owner/repo",
               "asset_pattern": "Mod.zip", "version_path": "$.name",
               "version_regex": "(\\d+\\.\\d+)"}),
        json!({"kind": "nexus", "game_domain": "cyberpunk2077", "mod_id": 1,
               "file_pattern": "Mod.7z", "version_path": "file_name"}),
    ] {
        validate(checkver.clone()).expect("valid rule");
        let manifest = parse(checkver.clone()).expect("parse");
        let serialized = serde_json::to_value(&manifest).expect("serialize");
        assert_eq!(serialized["checkver"], checkver);
    }
    let plain = parse(json!({"kind": "github-release", "repository": "owner/repo",
                             "asset_pattern": "Mod.zip"}))
    .expect("plain");
    let serialized = serde_json::to_value(&plain).expect("serialize");
    assert!(serialized["checkver"].get("version_path").is_none());
    assert!(serialized["checkver"].get("version_regex").is_none());
}

#[test]
fn checkver_malformed_rules_and_tag_fields_name_the_field() {
    for (checkver, field) in [
        (
            json!({"kind": "git-tag", "repository": "owner/repo", "tag_pattern": ""}),
            "checkver.tag_pattern",
        ),
        (
            json!({"kind": "git-tag", "repository": "owner", "tag_pattern": "v*"}),
            "checkver.repository",
        ),
        (
            json!({"kind": "git-tag", "repository": "owner/repo", "tag_pattern": "v*",
                   "version_regex": "(a)(b)"}),
            "checkver.version_regex",
        ),
        (
            json!({"kind": "github-release", "repository": "owner/repo",
                   "asset_pattern": "Mod.zip", "version_regex": "("}),
            "checkver.version_regex",
        ),
        (
            json!({"kind": "nexus", "game_domain": "cyberpunk2077", "mod_id": 1,
                   "file_pattern": "Mod.7z", "version_path": "a..b"}),
            "checkver.version_path",
        ),
    ] {
        let error = format!("{:#}", validate(checkver.clone()).unwrap_err());
        assert!(
            error.contains("package test-game/top") && error.contains(field),
            "{checkver}: {error}"
        );
    }
    for (checkver, field) in [
        (
            json!({"kind": "git-tag", "repository": "owner/repo", "tag_pattern": 1}),
            "tag_pattern",
        ),
        (
            json!({"kind": "github-release", "repository": "owner/repo",
                   "asset_pattern": "Mod.zip", "version_path": 3}),
            "version_path",
        ),
        (
            json!({"kind": "git-tag", "repository": "owner/repo", "tag_pattern": "v*",
                   "version_path": "name"}),
            "version_path",
        ),
    ] {
        let error = format!("{:#}", parse(checkver.clone()).unwrap_err());
        assert!(
            error.contains("checkver") && error.contains(field),
            "{error}"
        );
    }
}

#[test]
fn a_nexus_rule_accepts_the_mod_ids_that_a_pinned_source_accepts() {
    let pinned = |mod_id: u64| {
        let mut manifest = parse(json!({"kind": "nexus", "game_domain": "cyberpunk2077",
                                        "mod_id": 1, "file_pattern": "Mod.zip"}))
        .expect("manifest");
        manifest.checkver = None;
        manifest.sources = serde_json::from_value(json!([{
            "kind": "nexus", "game_domain": "cyberpunk2077", "mod_id": mod_id,
            "file_id": 1, "file_name": "Mod.zip"
        }]))
        .expect("nexus source");
        manifest.validate("test-game", "top")
    };
    for (mod_id, accepted) in [
        (0, false),
        (1, true),
        (9_999_999_999, true),
        (10_000_000_000, false),
        (u64::MAX, false),
    ] {
        let rule = validate(json!({"kind": "nexus", "game_domain": "cyberpunk2077",
                                   "mod_id": mod_id, "file_pattern": "Mod.zip"}));
        assert_eq!(rule.is_ok(), accepted, "rule {mod_id}: {rule:?}");
        let source = pinned(mod_id);
        assert_eq!(source.is_ok(), accepted, "source {mod_id}: {source:?}");
    }
}
