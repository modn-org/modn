#[path = "support/catalog.rs"]
mod catalog;
#[path = "support/main_bucket.rs"]
mod main_bucket;
#[path = "support/online_world.rs"]
mod online_world;
#[path = "support/provider_site.rs"]
mod provider_site;

use online_world::{answer_of, dotnet_library, World};
use serde_json::{json, Value};
use std::fs;

fn library(mark: u8) -> Vec<u8> {
    let mut bytes = dotnet_library();
    bytes.push(mark);
    bytes
}

fn world_with_news() -> World {
    let world = World::new();
    answer_of(&world.install(&["Team/Boats", "--yes"]));
    world.publish("Loader", "5.5.0", &[], &library(5));
    world.publish("Boats", "1.3.0", &["Team-Loader-5.5.0"], &library(3));
    world.forget_answers();
    world
}

fn update(world: &World, args: &[&str]) -> Value {
    let command: Vec<&str> = [&["online", "update"], args].concat();
    answer_of(&world.run(&command))
}

fn id_of(world: &World, name: &str) -> String {
    let listed = answer_of(&world.run(&["list"]));
    let found = listed
        .as_array()
        .expect("packages")
        .iter()
        .find(|package| package["provider"]["package"] == name);
    found.expect("package")["id"]
        .as_str()
        .expect("ID")
        .to_owned()
}

fn version_of(world: &World, name: &str) -> String {
    let listed = answer_of(&world.run(&["list"]));
    let found = listed
        .as_array()
        .expect("packages")
        .iter()
        .find(|package| package["provider"]["package"] == name);
    let version = &found.expect("package")["provider"]["version"];
    version.as_str().expect("version").to_owned()
}

#[test]
fn an_update_also_updates_a_needed_mod_that_is_too_old() {
    let world = world_with_news();
    let plan = update(&world, &["Team/Boats", "--dry-run"]);
    let steps: Vec<[&Value; 3]> = plan["packages"]
        .as_array()
        .expect("packages")
        .iter()
        .map(|step| ["package", "replaced_version", "version"].map(|name| &step[name]))
        .collect();
    assert_eq!(
        steps,
        [
            [&json!("Team/Loader"), &json!("5.4.0"), &json!("5.5.0")],
            [&json!("Team/Boats"), &json!("1.2.0"), &json!("1.3.0")],
        ]
    );
    let before = world.downloads();
    let review = update(&world, &["Team/Boats", "--dry-run", "--download"]);
    assert_eq!(world.downloads(), before + 2);
    assert_eq!(review["reviewable"], true, "{review}");
    assert_eq!(world.file("Boats"), dotnet_library());

    let identity = review["review_identity"].as_str().expect("identity");
    let done = update(&world, &["Team/Boats", "--yes", "--review", identity]);
    assert_eq!(world.file("Loader"), library(5));
    assert_eq!(world.file("Boats"), library(3));
    assert_eq!(world.installed(), 2);
    let undo = |index: usize| {
        let id = done["changes"][index]["operation_id"].as_str();
        id.expect("operation").to_owned()
    };
    assert_ne!(undo(0), undo(1));
    assert_eq!(done["operation_id"], undo(1).as_str());
    world.refused(&["uninstall", "Team/Loader", "--yes"], "", "Team/Boats");

    for flag in ["--dry-run", "--yes"] {
        world.refused(
            &["undo", &undo(0), flag],
            "PLAN_BLOCKED",
            "Team/Boats needs Team/Loader >=5.5.0",
        );
    }
    answer_of(&world.run(&["undo", &undo(1), "--yes"]));
    assert_eq!(world.file("Boats"), dotnet_library());
    assert_eq!(version_of(&world, "Team/Boats"), "1.2.0");
    answer_of(&world.run(&["undo", &undo(0), "--yes"]));
    assert_eq!(world.file("Loader"), dotnet_library());
    world.refused(&["uninstall", "Team/Loader", "--yes"], "", "Team/Boats");
}

#[test]
fn a_preview_names_an_installed_mod_that_is_not_ready() {
    let world = World::new();
    answer_of(&world.install(&["Team/Loader", "--yes"]));
    let preview = ["Team/Boats", "--dry-run"];
    world.publish("Boats", "1.3.0", &["Team-Loader-5.5.0"], &library(3));
    let plan = answer_of(&world.install(&preview));
    assert_eq!(plan["unready"]["reason"], "older");
    assert_eq!(plan["unready"]["installed"], "5.4.0");
    assert_eq!(plan["unready"]["version"], "5.5.0");

    world.publish("Boats", "1.2.0", &["Team-Loader-5.4.0"], &library(3));
    world.forget_answers();
    fs::write(world.fixture.game.join("addons/Loader.dll"), b"edited").expect("edit");
    let plan = answer_of(&world.install(&preview));
    assert_eq!(plan["unready"]["reason"], "damaged");
    assert_eq!(plan["unready"]["id"], id_of(&world, "Team/Loader").as_str());
}

#[test]
fn an_update_installs_a_mod_that_the_new_version_needs() {
    let world = World::new();
    answer_of(&world.install(&["Team/Loader", "--yes"]));
    world.publish("Config", "1.0.0", &[], &library(1));
    world.publish("Loader", "5.5.0", &["Team-Config-1.0.0"], &library(5));
    world.forget_answers();
    let done = update(&world, &["Team/Loader", "--yes"]);
    assert_eq!(done["changes"][0]["replaced_version"], Value::Null);
    assert_eq!(done["changes"][1]["replaced_version"], "5.4.0");
    assert!(world.has("Config"));
    world.refused(&["uninstall", "Team/Config", "--yes"], "", "Team/Loader");
}

#[test]
fn a_current_a_foreign_and_a_pinned_mod_do_not_change() {
    let world = World::new();
    let absent = ["online", "update", "Team/Boats", "--yes"];
    world.refused(&absent, "", "");
    answer_of(&world.install(&["Team/Loader", "--yes"]));
    world.refused(
        &absent,
        "PACKAGE_NOT_FOUND",
        "not installed from Thunderstore",
    );
    for newest in ["5.4.0", "5.3.0"] {
        world.publish("Loader", newest, &[], &library(1));
        world.forget_answers();
        let same = update(&world, &["Team/Loader", "--yes"]);
        assert_eq!(same["changes"], json!([]), "{newest}");
    }
    assert_eq!(world.file("Loader"), dotnet_library());

    let world = world_with_news();
    let loader = id_of(&world, "Team/Loader");
    answer_of(&world.run(&["pin", &loader]));
    for name in ["Team/Loader", "Team/Boats"] {
        for flag in ["--dry-run", "--yes"] {
            let args = ["online", "update", name, flag];
            world.refused(&args, "PACKAGE_PINNED", &loader);
        }
    }
    assert_eq!(world.file("Boats"), dotnet_library());
    let listed = answer_of(&world.run(&["online", "outdated"]));
    let row = |name: &str| {
        let rows = listed["mods"].as_array().expect("mods");
        rows.iter().find(|row| row["package"] == name).expect("row")
    };
    assert_eq!(row("Team/Loader")["pinned"], true);
    assert_eq!(row("Team/Boats")["newest"], "1.3.0");
}

#[test]
fn a_named_version_can_be_lower_when_no_other_mod_needs_more() {
    let world = world_with_news();
    update(&world, &["Team/Boats", "--yes"]);
    let lower = ["online", "update", "Team/Loader", "--version", "5.4.0"];
    for flag in ["--dry-run", "--yes"] {
        let args = [&lower[..], &[flag]].concat();
        world.refused(
            &args,
            "PLAN_BLOCKED",
            "Team/Boats needs Team/Loader >=5.5.0",
        );
    }
    update(&world, &["Team/Boats", "--version", "1.2.0", "--yes"]);
    assert_eq!(world.file("Boats"), dotnet_library());
    update(&world, &["Team/Loader", "--version", "5.4.0", "--yes"]);
    assert_eq!(world.file("Loader"), dotnet_library());
}

#[test]
fn a_mod_with_other_files_after_an_earlier_step_does_not_change() {
    let world = world_with_news();
    world.publish("Config", "1.0.0", &[], &library(1));
    let needs = ["Team-Loader-5.4.0", "Team-Config-1.0.0"];
    world.publish("Boats", "1.3.0", &needs, &library(3));
    let policy = world.fixture.modules.join("test-game/main.lua");
    let script = fs::read_to_string(&policy).expect("policy");
    let moved = r#"(metadata("addons/Config.dll") and "moved/" or "addons/") .."#;
    assert!(script.contains(r#""addons/" .."#));
    fs::write(&policy, script.replace(r#""addons/" .."#, moved)).expect("policy");
    let args = ["online", "update", "Team/Boats", "--yes"];
    world.refused(
        &args,
        "PLAN_STALE",
        "the update stopped after Team/Config: the file list of this package changed",
    );
    assert!(world.has("Config"));
    assert_eq!(world.file("Boats"), dotnet_library());
    assert_eq!(version_of(&world, "Team/Boats"), "1.2.0");
}

#[test]
fn a_damaged_mod_that_has_to_change_stops_the_update_before_it_starts() {
    for damaged in ["Boats", "Loader"] {
        let world = world_with_news();
        let file = world.fixture.game.join(format!("addons/{damaged}.dll"));
        fs::write(&file, b"edited").expect("edit");
        let plan = update(&world, &["Team/Boats", "--dry-run"]);
        assert_eq!(plan["unready"]["reason"], "damaged");
        assert_eq!(plan["unready"]["package"], format!("Team/{damaged}"));
        let args = ["online", "update", "Team/Boats", "--yes"];
        let text = format!("Team/{damaged} is installed, but its files are missing or changed");
        world.refused(&args, "DEPENDENCY_MISSING", &text);
        assert_eq!(version_of(&world, "Team/Loader"), "5.4.0");
    }
}

#[test]
fn a_cycle_through_an_installed_mod_stops_the_update_before_it_starts() {
    let world = World::new();
    answer_of(&world.install(&["Team/Boats", "--yes"]));
    world.publish("Config", "1.0.0", &["Team-Boats-1.2.0"], &library(1));
    world.publish("Loader", "5.5.0", &["Team-Config-1.0.0"], &library(5));
    world.forget_answers();
    for flag in ["--dry-run", "--yes"] {
        let args = ["online", "update", "Team/Loader", flag];
        world.refused(&args, "PLAN_BLOCKED", "dependency cycle");
    }
    assert!(!world.has("Config"));
}

#[test]
fn an_old_answer_does_not_say_that_a_mod_is_current() {
    let world = World::new();
    answer_of(&world.install(&["Team/Loader", "--yes"]));
    world.age_answers();
    let listing = "/thunderstore.io/api/cyberstorm/listing/valheim/Team/Loader/";
    world.site.set(listing, 503, Vec::new());
    world.refused(
        &["online", "update", "Team/Loader", "--yes"],
        "PROVIDER_UNAVAILABLE",
        "Thunderstore does not answer",
    );
    let listed = answer_of(&world.run(&["online", "outdated"]));
    let age = listed["mods"][0]["stale_seconds"].as_u64();
    assert!(age >= Some(7200), "{listed}");
}

#[test]
fn native_code_in_the_new_version_needs_its_own_approval() {
    let world = world_with_news();
    world.publish("Boats", "1.3.0", &["Team-Loader-5.5.0"], b"native");
    let args = ["online", "update", "Team/Boats", "--yes"];
    world.refused(&args, "NATIVE_INJECTOR_NOT_ALLOWED", "Team/Boats");
    assert_eq!(world.file("Loader"), dotnet_library());
    update(&world, &["Team/Boats", "--yes", "--allow-native-injector"]);
    assert_eq!(world.file("Boats"), b"native");
}

#[test]
fn the_review_of_another_mod_does_not_allow_an_update() {
    let world = world_with_news();
    let review = update(&world, &["Team/Loader", "--dry-run", "--download"]);
    let identity = review["review_identity"].as_str().expect("identity");
    let args = [
        "online",
        "update",
        "Team/Boats",
        "--yes",
        "--review",
        identity,
    ];
    world.refused(&args, "PLAN_STALE", "changed since review");
    assert_eq!(world.file("Loader"), dotnet_library());
}

#[test]
fn the_list_shows_each_newest_version_and_each_failure() {
    let world = world_with_news();
    let listing = "/thunderstore.io/api/cyberstorm/listing/valheim/Team/Loader/";
    world.site.set(listing, 404, b"{}".to_vec());
    let listed = answer_of(&world.run(&["online", "outdated"]));
    let rows = listed["mods"].as_array().expect("mods");
    assert_eq!(rows.len(), 2);
    let row = |name: &str| rows.iter().find(|row| row["package"] == name).expect("row");
    let boats = row("Team/Boats");
    assert_eq!(boats["installed"], "1.2.0");
    assert_eq!(boats["newest"], "1.3.0");
    assert_eq!(
        (&boats["outdated"], &boats["error"]),
        (&json!(true), &Value::Null)
    );
    assert_eq!(boats["id"], id_of(&world, "Team/Boats").as_str());
    let loader = row("Team/Loader");
    assert_eq!(loader["outdated"], Value::Null);
    assert_eq!(loader["error"]["code"], "MOD_NOT_FOUND");
}

#[test]
fn a_mod_without_a_version_on_the_site_is_not_current() {
    let world = World::new();
    answer_of(&world.install(&["Team/Loader", "--yes"]));
    world.forget_answers();
    world.site.json(
        "/thunderstore.io/api/cyberstorm/listing/valheim/Team/Loader/",
        &json!({
            "categories": [], "description": "Text.", "download_count": 1,
            "icon_url": null, "is_deprecated": false, "is_nsfw": false,
            "last_updated": "2026-10-28T15:59:56.112484Z", "name": "Loader",
            "namespace": "Team", "rating_count": 1, "latest_version_number": null,
        }),
    );
    let listed = answer_of(&world.run(&["online", "outdated"]));
    let row = &listed["mods"][0];
    assert_eq!(row["error"], Value::Null);
    assert_eq!(
        (&row["newest"], &row["outdated"]),
        (&Value::Null, &Value::Null)
    );
}
