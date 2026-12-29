#[path = "support/checkver_fixture.rs"]
mod checkver_fixture;
#[path = "support/git_fixture.rs"]
mod git_fixture;
#[path = "support/main_bucket.rs"]
mod main_bucket;

use checkver_fixture::{git_manifest, json_output, stderr, stdout, Fixture};
use serde_json::{json, Value};
use std::fs;

#[test]
fn checkver_git_tag_reports_and_updates_to_the_highest_tag() {
    let fixture = Fixture::new();
    let repository = git_fixture::repository(fixture.temp.path());
    let bare = repository.base.join("fixture/project.git");
    for (name, commit) in [
        ("release-1.0", &repository.commit),
        ("release-1.2", &repository.later),
        ("release-2.0-beta.1", &repository.later),
    ] {
        tag(&bare, name, commit);
    }
    let checkver = json!({
        "kind": "git-tag",
        "repository": "fixture/project",
        "tag_pattern": "release-*",
        "version_regex": "release-(.+)"
    });
    let mut dated = git_manifest(
        "test-game",
        "tagged",
        "1.0",
        &repository.commit,
        checkver.clone(),
    );
    dated["released_on"] = json!("2026-01-01");
    fixture.write("test-game", "tagged", &dated);
    let host = git_fixture::file_url(&repository.base);
    let env = [("MODN_TEST_CHECKVER_GITHUB_HOST", host.as_str())];

    let output = fixture.run(&env, &["--json", "catalog", "checkver"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let value = json_output(&output);
    let package = &value["packages"][0];
    assert_eq!(package["kind"], "git-tag", "{value}");
    assert_eq!(package["status"], "update_available", "{value}");
    assert_eq!(package["latest_version"], "1.2", "{value}");

    let output = fixture.run(&env, &["catalog", "checkver", "--update"]);
    assert!(
        output.status.success(),
        "{}\n{}",
        stderr(&output),
        stdout(&output)
    );
    assert!(
        stdout(&output).contains("warning: test-game/tagged: removed released_on"),
        "{}",
        stdout(&output)
    );
    let manifest: Value = serde_json::from_slice(
        &fs::read(fixture.manifest_path("test-game", "tagged")).expect("manifest"),
    )
    .expect("manifest JSON");
    assert_eq!(manifest["version"], "1.2", "{manifest}");
    assert_eq!(manifest["sources"][0]["commit"], repository.later);
    assert_eq!(manifest["checkver"], checkver);
    assert!(manifest.get("released_on").is_none(), "{manifest}");

    let check = fixture.run(&env, &["catalog", "checkver"]);
    assert!(check.status.success(), "{}", stderr(&check));
    assert!(stdout(&check).contains("up_to_date"), "{}", stdout(&check));
}

fn tag(bare: &std::path::Path, name: &str, commit: &str) {
    git_fixture::git(
        bare,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "tag",
            "-a",
            name,
            "-m",
            name,
            commit,
        ],
    );
}
