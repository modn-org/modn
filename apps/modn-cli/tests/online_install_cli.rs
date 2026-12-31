#[path = "support/catalog.rs"]
mod catalog;
#[path = "support/main_bucket.rs"]
mod main_bucket;
#[path = "support/online_world.rs"]
mod online_world;
#[path = "support/provider_site.rs"]
mod provider_site;

use online_world::{answer_of, archive, World, LOADER};
use serde_json::{json, Value};
use std::fs;

const PIN: &str = "1111111111111111111111111111111111111111111111111111111111111111";

#[test]
fn a_preview_names_the_needed_mods_and_downloads_only_on_request() {
    let world = World::new();
    let plan = answer_of(&world.install(&["Team/Boats", "--dry-run"]));
    assert_eq!(plan["notice"], "Not reviewed by Modn");
    assert_eq!(plan["review_identity"], Value::Null);
    let packages = plan["packages"].as_array().expect("packages");
    let names: Vec<&Value> = packages.iter().map(|it| &it["package"]).collect();
    assert_eq!(names, ["Team/Loader", "Team/Boats"]);
    assert_eq!(packages[1]["needs"][0]["package"], "Team/Loader");
    assert_eq!(packages[1]["needs"][0]["version"], "5.4.0");
    assert_eq!(packages[1]["known_blake3"], Value::Null);
    assert_eq!(world.downloads(), 0);

    let review = answer_of(&world.install(&["Team/Boats", "--dry-run", "--download"]));
    assert_eq!(review["reviewable"], true);
    assert_eq!(world.downloads(), 2);
    let boats = &review["packages"][1];
    assert_eq!(boats["plugins"], json!(["addons/Boats.dll"]));
    assert_eq!(boats["native_libraries"], json!([]));
    assert_eq!(
        boats["plan"]["operations"][0]["destination"],
        "addons/Boats.dll"
    );
    assert!(!world.has("Boats") && !world.has("Loader"));
    assert_eq!(world.installed(), 0);
}

#[test]
fn a_reviewed_install_is_one_operation_with_one_undo() {
    let world = World::new();
    let preview = ["Team/Boats", "--dry-run", "--download"];
    let review = answer_of(&world.install(&preview));
    let identity = review["review_identity"].as_str().expect("identity");
    let done = answer_of(&world.install(&["Team/Boats", "--yes", "--review", identity]));
    assert_eq!(world.downloads(), 2, "the preview filled the cache");
    assert!(world.has("Boats") && world.has("Loader"));
    let loader = &done["packages"][0];
    assert_eq!(loader["provider"]["package"], "Team/Loader");
    let library = answer_of(&world.run(&["browse", "team/boats"]));
    let boats = &library["items"][0];
    assert_eq!(boats["name"], "Team/Boats");
    assert_eq!(boats["package"]["provider"]["version"], "1.2.0");

    world.refused(&["uninstall", "Team/Loader", "--yes"], "", "Team/Boats");
    world.refused(
        &["online", "install", "Team/Boats", "--yes"],
        "ALREADY_INSTALLED",
        "Team/Boats",
    );
    let operation = done["operation_id"].as_str().expect("operation");
    answer_of(&world.run(&["undo", operation, "--yes"]));
    assert!(!world.has("Boats") && !world.has("Loader"));
    assert_eq!(world.installed(), 0);

    let known = answer_of(&world.install(&["Team/Boats", "--dry-run"]));
    assert!(known["packages"][0]["known_blake3"].is_string());
}

#[test]
fn an_uninstalled_mod_comes_back_with_its_origin_and_needs() {
    let world = World::new();
    answer_of(&world.install(&["Team/Boats", "--yes"]));
    answer_of(&world.run(&["uninstall", "Team/Boats", "--yes"]));
    assert!(!world.has("Boats") && world.has("Loader"));
    let history = answer_of(&world.run(&["history"]));
    let target = history["operations"][0]["id"]
        .as_str()
        .or_else(|| history[0]["id"].as_str())
        .expect("operation");
    answer_of(&world.run(&["undo", target, "--yes"]));
    assert!(world.has("Boats"));
    world.refused(&["uninstall", "Team/Loader", "--yes"], "", "Team/Boats");
    assert_eq!(world.downloads(), 2);
}

#[test]
fn native_code_and_executables_need_their_own_approval() {
    let world = World::new();
    world.publish("Loader", "5.4.0", &[], b"native");
    let review = answer_of(&world.install(&["Team/Boats", "--dry-run", "--download"]));
    assert_eq!(
        review["packages"][0]["native_libraries"],
        json!(["addons/Loader.dll"])
    );
    let install = ["online", "install", "Team/Boats", "--yes"];
    world.refused(&install, "NATIVE_INJECTOR_NOT_ALLOWED", "Team/Loader");
    assert_eq!(world.installed(), 0);
    let approved = ["Team/Boats", "--yes", "--allow-native-injector"];
    answer_of(&world.install(&approved));

    answer_of(&world.run(&["uninstall", "Team/Boats", "--yes"]));
    let done = answer_of(&world.run(&["uninstall", "Team/Loader", "--yes"]));
    let target = done["operation_id"].as_str().expect("operation").to_owned();
    let undo = ["undo", &target, "--yes"];
    world.refused(&undo, "NATIVE_INJECTOR_NOT_ALLOWED", "Team/Loader");
    answer_of(&world.run(&["undo", &target, "--yes", "--allow-native-injector"]));
    assert!(world.has("Loader"));

    let tool = archive(&[("package/plugins/tools/run.exe", b"tool".to_vec())]);
    world.serve("Tool", "1.0.0", &[], &tool);
    world.refused(
        &["online", "install", "Team/Tool", "--yes"],
        "PLAN_BLOCKED",
        "Team/Tool",
    );
    answer_of(&world.install(&["Team/Tool", "--yes", "--allow-executable", "tools/run.exe"]));
    assert!(world.fixture.game.join("tools/run.exe").exists());
}

#[test]
fn other_bytes_for_an_installed_version_are_refused_later() {
    let world = World::new();
    answer_of(&world.install(&["Team/Loader", "--yes"]));
    answer_of(&world.run(&["uninstall", "Team/Loader", "--yes"]));
    fs::remove_dir_all(world.fixture.state.join("cache")).expect("empty cache");
    world.publish("Loader", "5.4.0", &[], b"other");
    world.refused(
        &["online", "install", "Team/Loader", "--yes"],
        "DIGEST_MISMATCH",
        "Team/Loader 5.4.0",
    );
    assert!(!world.has("Loader"));
}

#[test]
fn a_changed_or_blocked_plan_writes_nothing() {
    let world = World::new();
    let review = answer_of(&world.install(&["Team/Loader", "--dry-run", "--download"]));
    let identity = review["review_identity"].as_str().expect("identity");
    let boats = [
        "online",
        "install",
        "Team/Boats",
        "--yes",
        "--review",
        identity,
    ];
    world.refused(&boats, "PLAN_STALE", "changed since review");
    world.refused(&["online", "install", "Team/Boats"], "", "--dry-run");

    let strange = archive(&[("strange.txt", b"text".to_vec())]);
    world.serve("Boats", "1.3.0", &[LOADER], &strange);
    fs::remove_dir_all(world.fixture.state.join("cache/providers")).expect("old answers");
    let install = ["online", "install", "Team/Boats", "--yes"];
    world.refused(&install, "PLAN_BLOCKED", "Team/Boats");
    let review = answer_of(&world.install(&["Team/Boats", "--dry-run", "--download"]));
    assert_eq!(review["reviewable"], false);
    assert_eq!(world.installed(), 0);
    assert!(!world.has("Loader"));
    answer_of(&world.install(&["Team/Boats", "--version", "1.2.0", "--yes"]));
}

fn carry(world: &World, id: &str, pin: &str) {
    let page = json!({"homepage": "https://thunderstore.io/c/valheim/p/Team/Loader/"});
    world
        .fixture
        .bucket_with("harbor", "test-game", id, pin, &[], page);
}

fn bucket_archive(world: &World, text: &str) -> (String, String) {
    let bytes = archive(&[("package/plugins/Loader.dll", text.into())]);
    let path = world.fixture.temp.path().join(format!("{text}.zip"));
    fs::write(&path, &bytes).expect("archive");
    let pin = blake3::hash(&bytes).to_hex().to_string();
    (path.to_str().expect("path").to_owned(), pin)
}

#[test]
fn a_needed_bucket_mod_updates_to_a_version_that_is_high_enough() {
    let world = World::new();
    let (old, pin) = bucket_archive(&world, "old");
    carry(&world, "another", PIN);
    let folder = world.fixture.temp.path().join("harbor/mods/test-game");
    let publish = |version: &str, pin: &str| {
        let manifest = fs::read(folder.join("another.json")).expect("manifest");
        let mut manifest: Value = serde_json::from_slice(&manifest).expect("JSON");
        manifest["id"] = json!("loader");
        manifest["version"] = json!(version);
        manifest["blake3"] = json!(pin);
        fs::write(folder.join("loader.json"), manifest.to_string()).expect("manifest");
    };
    let loader = "harbor/test-game/loader";
    publish("5.4.0", &pin);
    answer_of(&world.run(&["install", loader, "--file", &old, "--yes"]));
    answer_of(&world.install(&["Team/Boats", "--yes"]));
    world.publish("Boats", "1.3.0", &["Team-Loader-5.10.0"], b"native");
    world.forget_answers();
    let plan = answer_of(&world.run(&["online", "update", "Team/Boats", "--dry-run"]));
    assert_eq!(plan["unready"]["reason"], "older");
    assert_eq!(plan["unready"]["catalog"]["mod_id"], "loader");

    let (new, pin) = bucket_archive(&world, "new");
    let update = ["update", loader, "--file", &new, "--yes"];
    publish("5.3.9", &pin);
    world.refused(&update, "", "Team/Boats requires loader >=5.4.0");
    publish("5.10.0", &pin);
    let done = answer_of(&world.run(&update));
    let library = fs::read(world.fixture.game.join("addons/Loader.dll")).expect("library");
    assert_eq!(library, b"new");
    world.refused(&["uninstall", loader, "--yes"], "", "Team/Boats");

    let native = "--allow-native-injector";
    answer_of(&world.run(&["online", "update", "Team/Boats", "--yes", native]));
    let undo = done["operation_id"].as_str().expect("operation");
    for flag in ["--dry-run", "--yes"] {
        let text = "Team/Boats needs Team/Loader >=5.10.0";
        world.refused(&["undo", undo, flag], "PLAN_BLOCKED", text);
    }
}

#[test]
fn a_mod_that_a_bucket_carries_comes_from_the_bucket() {
    let world = World::new();
    carry(&world, "loader", PIN);
    let command = "modn install harbor/test-game/loader";
    for (package, code) in [
        ("Team/Loader", "INVALID_ARGUMENTS"),
        ("Team/Boats", "DEPENDENCY_MISSING"),
    ] {
        world.refused(&["online", "install", package, "--yes"], code, command);
    }
    let plan = answer_of(&world.install(&["Team/Boats", "--dry-run", "--download"]));
    assert_eq!(plan["reviewable"], false);
    let need = json!({
        "package": "Team/Loader", "version": "5.4.0", "reason": "in_bucket",
        "catalog": {"bucket": "harbor", "game_id": "test-game", "mod_id": "loader"},
    });
    assert_eq!(plan["unready"], need);
    assert_eq!(world.downloads(), 0);
}
