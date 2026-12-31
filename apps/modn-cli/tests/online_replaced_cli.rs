#[path = "support/catalog.rs"]
mod catalog;
#[path = "support/main_bucket.rs"]
mod main_bucket;
#[path = "support/online_world.rs"]
mod online_world;
#[path = "support/provider_site.rs"]
mod provider_site;

use online_world::{answer_of, archive, dotnet_library, World};
use serde_json::{json, Value};
use std::fs;

fn publish(world: &World, name: &str, version: &str, needs: &[&str], libraries: &[&str]) {
    let files: Vec<(String, Vec<u8>)> = libraries
        .iter()
        .map(|library| {
            let mut bytes = dotnet_library();
            bytes.extend(format!("{name} {version}").bytes());
            (format!("package/plugins/{library}.dll"), bytes)
        })
        .collect();
    let files: Vec<(&str, Vec<u8>)> = files
        .iter()
        .map(|(path, bytes)| (path.as_str(), bytes.clone()))
        .collect();
    world.serve(name, version, needs, &archive(&files));
}

fn change_policy(world: &World, old: &str, new: &str) {
    let main = world.fixture.modules.join("test-game/main.lua");
    let policy = fs::read_to_string(&main).expect("policy");
    assert!(policy.contains(old));
    fs::write(&main, policy.replace(old, new)).expect("policy");
}

fn folder_for(world: &World, sources: &str) {
    let kind = "kind = \"test-plugin\",";
    let folder = format!("{kind} owned_directory = {sources} and \"addons\" or nil,");
    change_policy(world, kind, &folder);
}

fn make_settings(world: &World) {
    let manifest = world.fixture.modules.join("test-game/module.json");
    let mut value: Value =
        serde_json::from_slice(&fs::read(&manifest).expect("module")).expect("JSON");
    value["settings"] = json!(["addons"]);
    fs::write(&manifest, value.to_string()).expect("module");
}

fn world_that_shares(loader: &[&str], boats: &[&str]) -> World {
    let world = World::new();
    publish(&world, "Loader", "5.4.0", &[], loader);
    publish(&world, "Boats", "1.2.0", &["Team-Loader-5.4.0"], boats);
    world
}

fn publish_news(world: &World, loader: &[&str], boats: &[&str]) {
    publish(world, "Loader", "5.5.0", &[], loader);
    publish(world, "Boats", "1.3.0", &["Team-Loader-5.5.0"], boats);
    world.forget_answers();
}

fn review(world: &World, change: &str) -> Value {
    answer_of(&world.run(&["online", change, "Team/Boats", "--dry-run", "--download"]))
}

fn replaced(review: &Value, index: usize) -> Vec<[String; 2]> {
    let entries = review["packages"][index]["plan"]["overrides"].as_array();
    entries
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|entry| {
            ["destination", "replaced_package"]
                .map(|name| entry[name].as_str().expect("text").to_owned())
        })
        .collect()
}

fn write(world: &World, change: &str, review: &Value) {
    let identity = review["review_identity"].as_str().expect("identity");
    let command = [
        "online",
        change,
        "Team/Boats",
        "--yes",
        "--review",
        identity,
    ];
    answer_of(&world.run(&command));
}

fn owner_text(world: &World, library: &str) -> String {
    let bytes = world.file(library);
    String::from_utf8_lossy(&bytes[dotnet_library().len()..]).into_owned()
}

#[test]
fn a_review_names_a_file_that_one_new_mod_takes_from_another() {
    let world = world_that_shares(&["Loader", "Shared"], &["Boats", "Shared"]);
    let review = review(&world, "install");
    assert_eq!(review["reviewable"], true, "{review}");
    assert!(replaced(&review, 0).is_empty());
    assert_eq!(
        replaced(&review, 1),
        [["addons/Shared.dll", "Team/Loader"].map(str::to_owned)]
    );
    assert_eq!(world.installed(), 0);
    write(&world, "install", &review);
    assert_eq!(owner_text(&world, "Shared"), "Boats 1.2.0");
}

#[test]
fn a_mod_that_a_needed_new_mod_blocks_stops_the_whole_install() {
    let world = world_that_shares(&["Loader", "Shared"], &["Boats", "Shared.dll/Part"]);
    let review = review(&world, "install");
    assert_eq!(review["reviewable"], false, "{review}");
    let plan = &review["packages"][1]["plan"];
    let blockers = &plan["blockers"];
    assert_eq!(plan["status"], "blocked");
    assert_eq!(blockers[0]["code"], "NEEDED_MOD_CONFLICT", "{blockers}");
    assert_eq!(review["packages"][0]["plan"]["blockers"], json!([]));
    world.refused(
        &["online", "install", "Team/Boats", "--yes"],
        "PLAN_BLOCKED",
        "addons/Shared.dll/Part.dll cannot be a file and a folder",
    );
    assert_eq!(world.installed(), 0);
    assert!(!world.has("Loader"));
}

#[test]
fn a_folder_that_one_new_mod_owns_blocks_the_other_mod() {
    for (owner, reason) in [
        ("Loader", "inside an exclusively owned directory"),
        ("Boats", "exclusive directory overlaps"),
    ] {
        let world = World::new();
        folder_for(&world, &format!("string.find(source, \"{owner}\")"));
        let review = review(&world, "install");
        let blockers = &review["packages"][1]["plan"]["blockers"];
        let message = blockers[0]["message"].as_str().expect("message");
        assert!(message.contains(reason), "{message}");
        assert_eq!(world.installed(), 0);
    }
}

#[test]
fn a_third_mod_is_reviewed_after_a_conflict_of_two_others() {
    let world = World::new();
    publish(&world, "Middle", "1.0.0", &[], &["Middle"]);
    let needs = ["Team-Loader-5.4.0", "Team-Middle-1.0.0"];
    publish(&world, "Boats", "1.2.0", &needs, &["Boats"]);
    folder_for(
        &world,
        "(string.find(source, \"Loader\") or string.find(source, \"Middle\"))",
    );
    let review = review(&world, "install");
    assert_eq!(review["packages"].as_array().map(Vec::len), Some(3));
    let blockers = &review["packages"][1]["plan"]["blockers"];
    assert_eq!(blockers[0]["code"], "NEEDED_MOD_CONFLICT", "{review}");
}

#[test]
fn two_new_mods_with_the_same_archive_are_blocked_in_the_review() {
    let world = World::new();
    let same = archive(&[("package/plugins/Same.dll", dotnet_library())]);
    world.serve("Loader", "5.4.0", &[], &same);
    world.serve("Boats", "1.2.0", &["Team-Loader-5.4.0"], &same);
    let review = review(&world, "install");
    let blockers = &review["packages"][1]["plan"]["blockers"];
    assert_eq!(blockers[0]["code"], "ALREADY_INSTALLED", "{review}");
    assert_eq!(review["packages"][0]["plan"]["blockers"], json!([]));
    world.refused(
        &["online", "install", "Team/Boats", "--yes"],
        "PLAN_BLOCKED",
        "ALREADY_INSTALLED",
    );
    assert_eq!(world.installed(), 0);
}

#[test]
fn an_update_to_the_same_archive_is_blocked_in_the_review() {
    let world = world_that_shares(&["Loader"], &["Boats"]);
    answer_of(&world.install(&["Team/Boats", "--yes"]));
    publish(&world, "Loader", "5.5.0", &[], &["Loader"]);
    let mut bytes = dotnet_library();
    bytes.extend(b"Boats 1.2.0");
    let same = archive(&[("package/plugins/Boats.dll", bytes)]);
    world.serve("Boats", "1.3.0", &["Team-Loader-5.5.0"], &same);
    world.forget_answers();
    let review = review(&world, "update");
    let blockers = &review["packages"][1]["plan"]["blockers"];
    assert_eq!(blockers[0]["code"], "ALREADY_INSTALLED", "{review}");
}

#[test]
fn a_mod_gets_a_file_back_before_its_own_update() {
    for settings in [false, true] {
        a_file_returns_to_the_next_mod(settings);
    }
}

fn a_file_returns_to_the_next_mod(settings: bool) {
    let world = World::new();
    if settings {
        make_settings(&world);
    }
    publish(&world, "Loader", "5.4.0", &[], &["Loader", "Shared"]);
    publish(&world, "Boats", "1.2.0", &[], &["Boats", "Shared"]);
    answer_of(&world.install(&["Team/Boats", "--yes"]));
    answer_of(&world.install(&["Team/Loader", "--yes"]));
    assert_eq!(owner_text(&world, "Shared"), "Loader 5.4.0");
    publish_news(&world, &["Loader"], &["Boats", "Shared"]);
    let review = review(&world, "update");
    assert_eq!(review["reviewable"], true, "{review}");
    assert!(replaced(&review, 1).is_empty(), "{review}");
    write(&world, "update", &review);
    assert_eq!(owner_text(&world, "Shared"), "Boats 1.3.0");
}

#[test]
fn two_new_mods_leave_a_settings_file_that_the_player_changed() {
    let world = world_that_shares(&["Loader", "Shared"], &["Boats", "Shared"]);
    make_settings(&world);
    publish(&world, "Rafts", "1.0.0", &[], &["Rafts", "Shared"]);
    answer_of(&world.install(&["Team/Rafts", "--yes"]));
    let shared = world.fixture.game.join("addons/Shared.dll");
    fs::write(&shared, b"edit of the player").expect("edit");
    let review = review(&world, "install");
    for package in review["packages"].as_array().expect("packages") {
        assert_eq!(
            package["plan"]["kept_settings"],
            json!(["addons/Shared.dll"])
        );
    }
    write(&world, "install", &review);
    assert_eq!(fs::read(&shared).expect("file"), b"edit of the player");
}

#[test]
fn a_new_mod_takes_a_settings_file_from_a_new_mod_that_took_it() {
    let world = world_that_shares(&["Loader", "Shared"], &["Boats", "Shared"]);
    make_settings(&world);
    publish(&world, "Rafts", "1.0.0", &[], &["Rafts", "Shared"]);
    answer_of(&world.install(&["Team/Rafts", "--yes"]));
    let review = review(&world, "install");
    assert_eq!(review["packages"][1]["plan"]["kept_settings"], json!(null));
    assert_eq!(
        replaced(&review, 1),
        [["addons/Shared.dll", "Team/Loader"].map(str::to_owned)]
    );
    write(&world, "install", &review);
    assert_eq!(owner_text(&world, "Shared"), "Boats 1.2.0");
}

#[test]
fn a_review_names_a_mod_that_came_from_a_file() {
    let world = world_that_shares(&["Loader", "Shared"], &["Boats"]);
    let file = world.fixture.temp.path().join("Handmade.zip");
    let shared = "package/plugins/Shared.dll";
    fs::write(&file, archive(&[(shared, dotnet_library())])).expect("archive");
    let path = file.to_str().expect("path");
    answer_of(&world.run(&["install", path, "--yes", "--allow-executable", shared]));
    let review = ["online", "install", "Team/Boats", "--dry-run", "--download"];
    let text = world.text(&review);
    let line = "  replaces addons/Shared.dll of Handmade";
    assert!(text.lines().any(|shown| shown == line), "{text}");
}

#[test]
fn an_update_names_a_file_that_moves_between_its_mods() {
    for settings in [false, true] {
        a_file_that_moves_is_named(settings);
    }
}

fn a_file_that_moves_is_named(settings: bool) {
    let world = world_that_shares(&["Loader"], &["Boats"]);
    if settings {
        make_settings(&world);
    }
    answer_of(&world.install(&["Team/Boats", "--yes"]));
    publish_news(&world, &["Loader", "Shared"], &["Boats", "Shared"]);
    let review = review(&world, "update");
    assert!(replaced(&review, 0).is_empty());
    assert_eq!(
        replaced(&review, 1),
        [["addons/Shared.dll", "Team/Loader"].map(str::to_owned)]
    );
    write(&world, "update", &review);
    assert_eq!(owner_text(&world, "Shared"), "Boats 1.3.0");
}

#[test]
fn an_update_does_not_name_a_file_that_its_mod_had_before() {
    let world = world_that_shares(&["Loader", "Shared"], &["Boats", "Shared"]);
    answer_of(&world.install(&["Team/Boats", "--yes"]));
    publish_news(&world, &["Loader", "Shared"], &["Boats", "Shared"]);
    let review = review(&world, "update");
    assert!(replaced(&review, 0).is_empty(), "{review}");
    assert!(replaced(&review, 1).is_empty(), "{review}");
    write(&world, "update", &review);
    assert_eq!(owner_text(&world, "Shared"), "Boats 1.3.0");
}

#[test]
fn an_update_lets_a_file_move_to_another_mod() {
    for settings in [false, true] {
        a_dropped_file_moves(settings);
    }
}

fn a_dropped_file_moves(settings: bool) {
    let world = world_that_shares(&["Loader", "Extra"], &["Boats"]);
    if settings {
        make_settings(&world);
    }
    answer_of(&world.install(&["Team/Boats", "--yes"]));
    publish_news(&world, &["Loader"], &["Boats", "Extra"]);
    let review = review(&world, "update");
    assert_eq!(review["reviewable"], true, "{review}");
    assert!(replaced(&review, 1).is_empty());
    write(&world, "update", &review);
    assert_eq!(owner_text(&world, "Extra"), "Boats 1.3.0");
}

#[test]
fn a_module_does_not_see_a_file_that_an_update_removes() {
    let world = world_that_shares(&["Loader", "Extra"], &["Boats"]);
    answer_of(&world.install(&["Team/Boats", "--yes"]));
    let start = "local blockers = {}";
    let check = format!(
        "{start}
        for _, file in ipairs(files) do
            if string.find(file.source, \"Boats\") then
                if not metadata(\"addons/Loader.dll\") or metadata(\"addons/Extra.dll\") then
                    table.insert(blockers, {{ code = \"WRONG_VIEW\", message = \"wrong view\" }})
                end
            end
        end"
    );
    change_policy(&world, start, &check);
    publish_news(&world, &["Loader"], &["Boats"]);
    let review = review(&world, "update");
    assert_eq!(review["reviewable"], true, "{review}");
    write(&world, "update", &review);
    assert_eq!(owner_text(&world, "Boats"), "Boats 1.3.0");
}

#[test]
fn an_update_names_the_mod_that_gets_a_file_back_before_it_is_replaced() {
    for settings in [false, true] {
        a_returned_file_is_named(settings);
    }
}

fn a_returned_file_is_named(settings: bool) {
    let world = world_that_shares(&["Loader", "Extra"], &["Boats"]);
    if settings {
        make_settings(&world);
    }
    publish(&world, "Rafts", "1.0.0", &[], &["Rafts", "Extra"]);
    answer_of(&world.install(&["Team/Rafts", "--yes"]));
    answer_of(&world.install(&["Team/Boats", "--yes"]));
    assert_eq!(owner_text(&world, "Extra"), "Loader 5.4.0");
    let listed = answer_of(&world.run(&["list"]));
    let rafts = listed
        .as_array()
        .expect("packages")
        .iter()
        .find(|package| package["provider"]["package"] == "Team/Rafts")
        .expect("rafts")["id"]
        .as_str()
        .expect("ID")
        .to_owned();
    publish_news(&world, &["Loader"], &["Boats", "Extra"]);
    let review = review(&world, "update");
    assert_eq!(
        review["packages"][1]["replaced_names"][&rafts],
        "Team/Rafts"
    );
    assert_eq!(
        replaced(&review, 1),
        [["addons/Extra.dll".to_owned(), rafts]]
    );
    write(&world, "update", &review);
    assert_eq!(owner_text(&world, "Extra"), "Boats 1.3.0");
}
