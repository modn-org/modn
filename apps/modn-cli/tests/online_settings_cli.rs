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
use std::path::PathBuf;

const EDIT: &[u8] = b"volume = 3";

fn world() -> World {
    let world = World::new();
    let module = world.fixture.modules.join("test-game");
    let manifest = module.join("module.json");
    let mut value: Value =
        serde_json::from_slice(&fs::read(&manifest).expect("module")).expect("JSON");
    value["settings"] = json!(["config"]);
    fs::write(&manifest, value.to_string()).expect("module");
    let policy = fs::read_to_string(module.join("main.lua")).expect("policy");
    let other = "elseif not (string.lower(source) == \"readme.md\"";
    assert!(policy.contains(other));
    let config = format!(
        "elseif string.sub(source, 1, 15) == \"package/config/\" then
            table.insert(operations, {{
                source = source,
                destination = \"config/\" .. string.sub(source, 16),
                kind = \"test-config\",
                package_root = \"\",
            }})
        {other}"
    );
    fs::write(module.join("main.lua"), policy.replace(other, &config)).expect("policy");
    publish(&world, "5.4.0", "old");
    world
}

fn publish(world: &World, version: &str, settings: &str) {
    let mut library = dotnet_library();
    library.extend(version.bytes());
    let files = [
        ("package/plugins/Loader.dll", library),
        ("package/config/Loader.cfg", settings.into()),
    ];
    world.serve("Loader", version, &[], &archive(&files));
}

fn settings_path(world: &World) -> PathBuf {
    world.fixture.game.join("config/Loader.cfg")
}

fn settings(world: &World) -> Vec<u8> {
    fs::read(settings_path(world)).expect("settings")
}

fn edit(world: &World) {
    fs::write(settings_path(world), EDIT).expect("edit");
}

fn loader_version(world: &World) -> String {
    let library = world.file("Loader");
    String::from_utf8(library[library.len() - 5..].to_vec()).expect("version")
}

fn done(world: &World, args: &[&str]) -> Value {
    answer_of(&world.run(&[args, &["--yes"]].concat()))
}

fn update(world: &World) -> Value {
    publish(world, "5.5.0", "new");
    world.forget_answers();
    done(world, &["online", "update", "Team/Loader"])
}

fn undo(world: &World, change: &Value) {
    let id = change["operation_id"].as_str().expect("operation");
    done(world, &["undo", id]);
}

fn undo_last(world: &World) {
    let history = answer_of(&world.run(&["history"]));
    let newest = &history.as_array().expect("history")[0];
    done(world, &["undo", newest["id"].as_str().expect("operation")]);
}

fn drift(world: &World) -> bool {
    let report = answer_of(&world.run(&["doctor"])).to_string();
    assert!(report.contains("owned_files"), "{report}");
    report.contains("OWNED_FILE_DRIFT")
}

#[test]
fn an_edited_settings_file_blocks_nothing_and_stays() {
    let world = world();
    done(&world, &["online", "install", "Team/Loader"]);
    edit(&world);
    assert!(!drift(&world));
    done(&world, &["online", "install", "Team/Boats"]);

    publish(&world, "5.5.0", "new");
    world.forget_answers();
    let preview = ["online", "update", "Team/Loader", "--dry-run", "--download"];
    let plan = answer_of(&world.run(&preview));
    assert_eq!(plan["reviewable"], true, "{plan}");
    let plan = &plan["packages"][0]["plan"];
    assert_eq!(plan["kept_settings"], json!(["config/Loader.cfg"]));
    assert_eq!(plan["operations"].as_array().expect("files").len(), 1);
    let change = update(&world);
    assert_eq!(
        (loader_version(&world), settings(&world)),
        ("5.5.0".into(), EDIT.into())
    );

    undo(&world, &change);
    assert_eq!(
        (loader_version(&world), settings(&world)),
        ("5.4.0".into(), EDIT.into())
    );
    done(&world, &["uninstall", "Team/Boats"]);
    done(&world, &["uninstall", "Team/Loader"]);
    assert!(!world.has("Loader"));
    assert_eq!(settings(&world), EDIT);
    assert_eq!(world.installed(), 0);

    undo_last(&world);
    assert_eq!(
        (loader_version(&world), settings(&world)),
        ("5.4.0".into(), EDIT.into())
    );
}

#[test]
fn an_unchanged_settings_file_follows_its_mod() {
    let world = world();
    done(&world, &["online", "install", "Team/Loader"]);
    let change = update(&world);
    assert_eq!(settings(&world), b"new");
    undo(&world, &change);
    assert_eq!(settings(&world), b"old");
    done(&world, &["uninstall", "Team/Loader"]);
    assert!(!settings_path(&world).exists());
    undo_last(&world);
    assert_eq!(settings(&world), b"old");
}

#[test]
fn an_undo_after_an_edit_leaves_the_edit() {
    let world = world();
    done(&world, &["online", "install", "Team/Loader"]);
    let change = update(&world);
    edit(&world);
    undo(&world, &change);
    assert_eq!(
        (loader_version(&world), settings(&world)),
        ("5.4.0".into(), EDIT.into())
    );
}

#[test]
fn a_settings_file_of_the_player_wins_over_the_one_of_the_mod() {
    let world = world();
    fs::create_dir_all(world.fixture.game.join("config")).expect("folder");
    edit(&world);
    done(&world, &["online", "install", "Team/Loader"]);
    assert_eq!(settings(&world), EDIT);
    done(&world, &["uninstall", "Team/Loader"]);
    assert_eq!(settings(&world), EDIT);

    fs::remove_file(settings_path(&world)).expect("the player removes it");
    undo_last(&world);
    assert_eq!(
        (loader_version(&world), settings(&world)),
        ("5.4.0".into(), b"old".to_vec())
    );
}

#[test]
fn a_missing_settings_file_is_a_fault() {
    let world = world();
    done(&world, &["online", "install", "Team/Loader"]);
    fs::remove_file(settings_path(&world)).expect("remove");
    assert!(drift(&world));
}

#[test]
fn a_mod_that_has_only_an_edited_settings_file_stays_usable() {
    let world = world();
    let files = [("package/config/Loader.cfg", b"old".to_vec())];
    world.serve("Loader", "5.4.0", &[], &archive(&files));
    done(&world, &["online", "install", "Team/Loader"]);
    edit(&world);
    done(&world, &["online", "install", "Team/Boats"]);
    done(&world, &["uninstall", "Team/Boats"]);

    let files = [("package/config/Loader.cfg", b"new".to_vec())];
    world.serve("Loader", "5.5.0", &[], &archive(&files));
    world.forget_answers();
    let change = done(&world, &["online", "update", "Team/Loader"]);
    undo(&world, &change);
    done(&world, &["uninstall", "Team/Loader"]);
    undo_last(&world);
    assert_eq!(world.installed(), 1);
    done(&world, &["uninstall", "Team/Loader"]);
    assert_eq!(settings(&world), EDIT);
    assert_eq!(world.installed(), 0);
}

fn install_rafts_over_the_loader(world: &World) -> Vec<u8> {
    done(world, &["online", "install", "Team/Loader"]);
    let files = [
        ("package/plugins/Rafts.dll", dotnet_library()),
        ("package/config/Loader.cfg", b"rafts".to_vec()),
    ];
    let rafts = archive(&files);
    world.serve("Rafts", "1.0.0", &[], &rafts);
    done(world, &["online", "install", "Team/Rafts"]);
    assert_eq!(settings(world), b"rafts");
    rafts
}

#[test]
fn an_edit_of_a_shared_settings_file_outlives_both_mods() {
    let world = world();
    install_rafts_over_the_loader(&world);
    edit(&world);
    for package in ["Team/Rafts", "Team/Loader"] {
        done(&world, &["uninstall", package]);
        assert_eq!(settings(&world), EDIT, "{package}");
    }
    assert_eq!(world.installed(), 0);
}

#[test]
fn an_undo_leaves_an_edit_of_a_shared_settings_file() {
    let world = world();
    install_rafts_over_the_loader(&world);
    done(&world, &["uninstall", "Team/Rafts"]);
    edit(&world);
    done(&world, &["undo"]);
    assert_eq!(settings(&world), EDIT);
    assert_eq!(world.installed(), 2);
}

#[test]
fn a_settings_file_of_another_mod_is_not_the_file_of_the_player() {
    let world = world();
    let rafts = install_rafts_over_the_loader(&world);
    done(&world, &["uninstall", "Team/Rafts"]);
    assert_eq!(settings(&world), b"old");
    let history = answer_of(&world.run(&["history"]));
    let newest = history[0]["id"].as_str().expect("operation");
    done(&world, &["undo", newest]);
    assert_eq!(settings(&world), b"rafts");
    done(&world, &["uninstall", "Team/Rafts"]);
    assert_eq!(settings(&world), b"old");

    let file = world.fixture.game.join("../Rafts.zip");
    fs::write(&file, &rafts).expect("archive");
    fs::write(
        world.fixture.game.join("addons/Rafts.dll"),
        dotnet_library(),
    )
    .expect("a manual mod");
    let file = file.to_str().expect("path");
    world.refused(
        &["adopt", file, "--acknowledge", "--yes"],
        "",
        "owned by another managed package",
    );
}

#[test]
fn a_mod_cannot_own_a_folder_with_settings() {
    let world = world();
    let main = world.fixture.modules.join("test-game/main.lua");
    let policy = fs::read_to_string(&main).expect("policy");
    let kind = "kind = \"test-config\",";
    for folder in ["config", "config/Loader"] {
        let owned = format!("{kind} owned_directory = \"{folder}\",");
        fs::write(&main, policy.replace(kind, &owned)).expect("policy");
        world.refused(
            &["online", "install", "Team/Loader", "--yes"],
            "SETTINGS_IN_OWNED_FOLDER",
            "config/Loader.cfg",
        );
    }
}

fn package_id(world: &World) -> String {
    let listed = answer_of(&world.run(&["list"]));
    listed[0]["id"].as_str().expect("id").to_owned()
}

fn write_both(world: &World, args: &[&str]) {
    answer_of(&world.run(&[args, &["--dry-run"]].concat()));
    done(world, args);
}

#[test]
fn a_profile_change_leaves_an_edited_settings_file() {
    let world = world();
    done(&world, &["online", "install", "Team/Loader"]);
    let id = package_id(&world);
    answer_of(&world.run(&["profile", "create", "empty"]));
    answer_of(&world.run(&["profile", "create", "same", "--clone", "default"]));

    write_both(&world, &["profile", "switch", "empty"]);
    assert!(!settings_path(&world).exists());
    write_both(&world, &["profile", "switch", "same"]);
    assert_eq!(settings(&world), b"old");
    edit(&world);
    for profile in ["default", "empty", "same"] {
        write_both(&world, &["profile", "switch", profile]);
        assert_eq!(settings(&world), EDIT, "{profile}");
        assert_eq!(world.has("Loader"), profile != "empty", "{profile}");
    }
    for change in ["disable", "enable"] {
        write_both(&world, &["profile", change, &id]);
        assert_eq!(settings(&world), EDIT, "{change}");
        assert_eq!(world.has("Loader"), change == "enable");
    }
}

#[test]
fn a_repair_leaves_an_edited_settings_file() {
    let world = world();
    done(&world, &["online", "install", "Team/Loader"]);
    edit(&world);
    let library = world.fixture.game.join("addons/Loader.dll");
    fs::remove_file(&library).expect("damage");
    write_both(&world, &["profile", "repair", &package_id(&world)]);
    assert_eq!(
        (loader_version(&world), settings(&world)),
        ("5.4.0".into(), EDIT.into())
    );

    fs::remove_file(settings_path(&world)).expect("remove");
    assert!(!drift(&world));
}

#[test]
fn a_preview_does_not_change_the_state_file() {
    let world = world();
    done(&world, &["online", "install", "Team/Loader"]);
    edit(&world);
    let state = world.fixture.state.join("state.sqlite");
    let before = fs::read(&state).expect("state");
    answer_of(&world.run(&["uninstall", "Team/Loader", "--dry-run"]));
    assert!(!drift(&world));
    assert_eq!(fs::read(&state).expect("state"), before);
}
