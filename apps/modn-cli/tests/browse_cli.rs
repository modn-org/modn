#[path = "support/catalog.rs"]
mod support;

#[path = "support/main_bucket.rs"]
mod main_bucket;
use serde_json::{json, Value};
use support::{error, Fixture};

fn page(fixture: &Fixture, args: &[&str]) -> Value {
    let mut all = vec!["--json", "--game", "test-game", "browse"];
    all.extend_from_slice(args);
    let result = fixture.run(&all);
    assert!(result.status.success(), "{}", error(&result));
    serde_json::from_slice(&result.stdout).expect("browse JSON")
}

fn ids(page: &Value) -> Vec<&str> {
    page["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| item["release"]["id"].as_str().expect("id"))
        .collect()
}

fn catalog() -> Fixture {
    let fixture = Fixture::new();
    fixture.register();
    let (archive, digest) = fixture.archive();
    let add = |id: &str, name: &str, dependencies: &[&str], tags: &[&str]| {
        fixture.bucket_with(
            id,
            "test-game",
            id,
            &digest,
            dependencies,
            json!({"name": name, "tags": tags}),
        );
    };
    add("one", "Cherry", &[], &["ui", "tools"]);
    add("two", "Apple", &[], &["ui"]);
    add("three", "Banana", &[], &["tools"]);
    let installed = fixture.run_paths(
        &[
            "--game",
            "test-game",
            "install",
            "one/test-game/one",
            "--yes",
            "--file",
        ],
        &[&archive],
    );
    assert!(installed.status.success(), "{}", error(&installed));
    fixture
}

#[test]
fn browse_filters_sorts_and_pages_the_mods_of_one_game() {
    let fixture = catalog();

    let first = page(&fixture, &["--page-size", "2"]);
    assert_eq!(ids(&first), ["two", "three"]);
    assert_eq!(
        (&first["total"], &first["page"], &first["pages"]),
        (&json!(3), &json!(1), &json!(2))
    );
    assert_eq!(
        first["tags"],
        json!([{"name": "tools", "count": 2}, {"name": "ui", "count": 2}])
    );
    assert_eq!(
        first["game"],
        json!({"all": 3, "installed": 1, "not_installed": 2, "update_available": 0})
    );
    assert_eq!(first["sorts"], json!(["name"]));
    let last = page(&fixture, &["--page-size", "2", "--page", "2"]);
    assert_eq!(ids(&last), ["one"]);
    assert_eq!(last["items"][0]["package"]["version"], "1.0");

    assert_eq!(
        ids(&page(&fixture, &["--tag", "ui", "--tag", "tools"])),
        ["one"]
    );
    assert_eq!(ids(&page(&fixture, &["--state", "installed"])), ["one"]);
    assert_eq!(
        ids(&page(
            &fixture,
            &["--state", "not-installed", "--sort", "new"]
        )),
        ["two", "three"]
    );
    assert!(ids(&page(&fixture, &["--state", "update-available"])).is_empty());
    assert_eq!(ids(&page(&fixture, &["BANANA"])), ["three"]);
}

#[test]
fn browse_marks_installed_mods_and_the_page_in_text() {
    let fixture = catalog();

    let result = fixture.run(&["--game", "test-game", "browse", "--state", "installed"]);

    assert!(result.status.success(), "{}", error(&result));
    assert_eq!(
        String::from_utf8_lossy(&result.stdout).replace("\r\n", "\n"),
        "Cherry (one/test-game/one), version 1.0 [installed 1.0]\nPage 1 of 1, 1 found.\n"
    );
}

#[test]
fn browse_marks_the_mods_that_the_active_profile_does_not_use() {
    let fixture = catalog();
    let run = |args: &[&str]| {
        let mut all = vec!["--game", "test-game"];
        all.extend_from_slice(args);
        let result = fixture.run(&all);
        assert!(result.status.success(), "{}", error(&result));
        String::from_utf8_lossy(&result.stdout).replace("\r\n", "\n")
    };
    let package = || page(&fixture, &["--state", "installed"])["items"][0]["package"].clone();
    let id = package()["id"].as_str().expect("package ID").to_owned();
    assert_eq!(package()["enabled"], true);

    let cache = fixture.state.join("cache");
    std::fs::create_dir_all(&cache).expect("cache folder");
    std::fs::copy(
        fixture.archive().0,
        cache.join("test-game#one#1.0#0000000.zip"),
    )
    .expect("cache entry");

    run(&["profile", "disable", &id, "--yes"]);
    assert_eq!(package()["enabled"], false);
    assert_eq!(
        run(&["browse", "--state", "installed"]),
        "Cherry (one/test-game/one), version 1.0 [installed 1.0] [disabled]\nPage 1 of 1, 1 found.\n"
    );

    run(&["profile", "enable", &id, "--yes"]);
    run(&["profile", "create", "spare"]);
    run(&["profile", "switch", "spare", "--yes"]);
    assert_eq!(package()["enabled"], false, "another profile has the mod");

    run(&["profile", "enable", &id, "--yes"]);
    assert_eq!(package()["enabled"], true);
}

#[test]
fn browse_refuses_an_impossible_page() {
    let fixture = Fixture::new();

    for args in [
        ["--page", "0"],
        ["--page-size", "0"],
        ["--page-size", "101"],
    ] {
        let result = fixture.run(&["browse", args[0], args[1]]);
        assert_eq!(result.status.code(), Some(2), "{args:?}");
    }
}
