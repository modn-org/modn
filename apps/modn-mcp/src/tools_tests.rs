//! Approval, root and bucket-trust boundaries of the expanded tools (#251).

use crate::config::{Config, Options};
use crate::tools;
use clap::Parser;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const GAME: &str = "sample-game";

struct Fixture {
    temporary: TempDir,
    game: PathBuf,
    archive: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temporary = tempfile::tempdir().expect("temporary fixture");
        std::fs::create_dir(temporary.path().join("modn")).expect("state");
        let game = temporary.path().join("game");
        std::fs::create_dir(&game).expect("game");
        let archive = temporary.path().join("a.zip");
        std::fs::write(&archive, b"fixture").expect("archive");
        Self {
            temporary,
            game,
            archive,
        }
    }

    fn state(&self) -> PathBuf {
        self.temporary.path().join("modn")
    }

    fn config(&self, extra: &[&str]) -> anyhow::Result<Config> {
        let mut args: Vec<OsString> = vec![
            "modn-mcp".into(),
            "--backend".into(),
            std::env::current_exe().expect("executable").into(),
            "--state-dir".into(),
            self.state().into(),
            "--allow-root".into(),
            self.temporary.path().into(),
        ];
        args.extend(extra.iter().map(OsString::from));
        Config::new(Options::try_parse_from(args)?)
    }

    fn input(&self, extra: Value) -> Value {
        let mut input = json!({"game_path":self.game,"game_id":GAME});
        for (key, value) in extra.as_object().expect("object") {
            input[key] = value.clone();
        }
        input
    }

    fn register(&self, name: &str, registration: Value) {
        let directory = self.state().join("buckets/registrations");
        std::fs::create_dir_all(&directory).expect("registrations");
        std::fs::write(
            directory.join(format!("{name}.json")),
            registration.to_string(),
        )
        .expect("registration");
    }
}

fn strings(args: &[OsString]) -> Vec<String> {
    args.iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

fn listed(allow_writes: bool) -> Vec<Value> {
    tools::list(allow_writes)["tools"]
        .as_array()
        .expect("tools")
        .clone()
}

fn names(allow_writes: bool) -> Vec<String> {
    listed(allow_writes)
        .iter()
        .map(|tool| tool["name"].as_str().expect("name").to_owned())
        .collect()
}

fn sample(field: &str, fixture: &Fixture) -> Value {
    match field {
        "game_path" => json!(fixture.game),
        "game_id" => json!(GAME),
        "archive" => json!(fixture.archive),
        "package" => json!("example"),
        "mod" => json!("main/sample-game/example"),
        "operation" => json!("op-1"),
        "review" => json!("review1"),
        "match" => json!([fixture.archive]),
        "profile" => json!("modded"),
        "query" => json!("example"),
        "approved" => json!(true),
        other => panic!("missing sample value for {other}"),
    }
}

fn schema_input(tool: &Value, fixture: &Fixture) -> Value {
    let properties = tool["inputSchema"]["properties"]
        .as_object()
        .expect("properties");
    let mut input = serde_json::Map::new();
    for field in properties.keys() {
        input.insert(field.clone(), sample(field, fixture));
    }
    Value::Object(input)
}

#[test]
fn every_write_needs_server_opt_in_and_approval() {
    let fixture = Fixture::new();
    let reader = fixture.config(&[]).expect("config");
    let writer = fixture.config(&["--allow-writes"]).expect("config");
    for (name, extra) in [
        ("install_archive", json!({"archive":fixture.archive})),
        ("install_catalog", json!({"mod":"main/sample-game/example"})),
        ("uninstall_package", json!({"package":"example"})),
        ("undo_operation", json!({})),
        ("switch_profile", json!({"profile":"modded"})),
    ] {
        let input = fixture.input(extra);
        assert!(
            tools::arguments(&writer, name, input.clone()).is_err(),
            "{name} ran without approval"
        );
        let mut unapproved = input.clone();
        unapproved["approved"] = json!(false);
        assert!(
            tools::arguments(&writer, name, unapproved).is_err(),
            "{name} ran with approved=false"
        );
        let mut approved = input;
        approved["approved"] = json!(true);
        assert!(
            tools::arguments(&reader, name, approved.clone()).is_err(),
            "{name} ran without --allow-writes"
        );
        let args = strings(&tools::arguments(&writer, name, approved).expect("approved"));
        assert_eq!(args.last().map(String::as_str), Some("--yes"), "{name}");
        assert!(!args.iter().any(|arg| arg == "--dry-run"));
        assert!(!tools::known(name, false));
    }
    assert_eq!(
        tools::list(true)["tools"].as_array().expect("tools").len(),
        20
    );
}

#[test]
fn previews_and_diagnostics_never_write_or_take_approval() {
    let fixture = Fixture::new();
    let config = fixture.config(&["--allow-writes"]).expect("config");
    for (name, extra, last) in [
        (
            "preview_catalog_install",
            json!({"mod":"main/sample-game/example"}),
            "--dry-run",
        ),
        ("preview_undo", json!({"operation":"op-1"}), "--dry-run"),
        ("doctor", json!({}), "--path"),
        ("list_packages", json!({}), "--path"),
        ("scan", json!({"match":[fixture.archive]}), "--match"),
        ("profile_list", json!({}), "--path"),
        ("conflicts", json!({"profile":"modded"}), "--profile"),
        (
            "preview_profile_switch",
            json!({"profile":"modded"}),
            "--dry-run",
        ),
    ] {
        let input = fixture.input(extra);
        let args = strings(&tools::arguments(&config, name, input.clone()).expect(name));
        assert!(!args.iter().any(|arg| arg == "--yes" || arg == "--download"));
        let position = args.iter().rposition(|arg| arg.starts_with("--"));
        assert_eq!(
            position.map(|index| args[index].as_str()),
            Some(last),
            "{name}"
        );
        let mut approved = input;
        approved["approved"] = json!(true);
        assert!(tools::arguments(&config, name, approved).is_err(), "{name}");
    }
    let history = tools::arguments(&config, "history", json!({"game_id":GAME})).expect("history");
    assert_eq!(strings(&history), ["--game", GAME, "history"]);
}

#[test]
fn paths_outside_the_roots_and_foreign_fields_are_refused() {
    let fixture = Fixture::new();
    let config = fixture.config(&["--allow-writes"]).expect("config");
    let outside = tempfile::tempdir().expect("outside");
    let foreign = outside.path().join("b.zip");
    std::fs::write(&foreign, b"fixture").expect("archive");
    for (name, input) in [
        ("doctor", json!({"game_path":outside.path(),"game_id":GAME})),
        ("scan", fixture.input(json!({"match":[foreign]}))),
        (
            "scan",
            fixture.input(json!({"match":vec![fixture.archive.clone(); 9]})),
        ),
        ("preview_undo", fixture.input(json!({"operation":"a/../b"}))),
        ("doctor", fixture.input(json!({"match":[fixture.archive]}))),
        (
            "install_catalog",
            fixture.input(json!({"mod":"main/sample-game/example","review":"abc","approved":true})),
        ),
        (
            "install_archive",
            fixture.input(json!({"archive":fixture.archive,"review":"--yes","approved":true})),
        ),
        ("history", json!({"game_id":"a/b"})),
    ] {
        assert!(
            tools::arguments(&config, name, input.clone()).is_err(),
            "{name} accepted {input}"
        );
    }
}

#[test]
fn catalog_tools_accept_only_main_and_allowed_buckets() {
    let fixture = Fixture::new();
    let config = fixture
        .config(&["--allow-writes", "--allow-bucket", "community"])
        .expect("config");
    let strict = fixture.config(&["--allow-writes"]).expect("config");
    for name in ["preview_catalog_install", "install_catalog"] {
        let call = |config: &Config, selector: &str| {
            let mut extra = json!({"mod": selector});
            if name == "install_catalog" {
                extra["approved"] = json!(true);
            }
            tools::arguments(config, name, fixture.input(extra))
        };
        assert!(call(&config, "main/sample-game/example").is_ok(), "{name}");
        assert!(
            call(&config, "community/sample-game/example").is_ok(),
            "{name}"
        );
        assert!(
            call(&strict, "community/sample-game/example").is_err(),
            "{name} allowed an unlisted bucket"
        );
        for refused in [
            "other/sample-game/example",
            "community/other-game/example",
            "main/other-game/example",
            "example",
            "sample-game/example",
            "community/sample-game/example/extra",
        ] {
            assert!(call(&config, refused).is_err(), "{name} accepted {refused}");
        }
    }
    for name in ["main", "a/b", "--yes"] {
        assert!(fixture.config(&["--allow-bucket", name]).is_err(), "{name}");
    }
}

fn git() -> Value {
    json!({"path":"buckets/community","git":{"revision":"x"},"module_trust":null})
}

#[test]
fn state_accepts_only_allowed_signed_registrations_without_module_trust() {
    let fixture = Fixture::new();
    fixture.register("community", git());
    assert!(fixture.config(&[]).is_err(), "unlisted bucket");
    assert!(fixture.config(&["--allow-bucket", "community"]).is_ok());

    let mut trusted = git();
    trusted["module_trust"] = json!({"fingerprint":"x"});
    fixture.register("community", trusted);
    assert!(fixture.config(&["--allow-bucket", "community"]).is_err());

    fixture.register("community", json!({"path":"C:/folder"}));
    assert!(fixture.config(&["--allow-bucket", "community"]).is_err());

    fixture.register("community", git());
    let modules = fixture.state().join("game-modules");
    std::fs::create_dir_all(modules.join("x")).expect("modules");
    assert!(fixture.config(&["--allow-bucket", "community"]).is_err());
    assert!(Path::new(&modules).exists());
}

#[test]
fn profile_tools_pass_one_profile_name_and_refuse_flags() {
    let fixture = Fixture::new();
    let config = fixture.config(&["--allow-writes"]).expect("config");
    let switch = tools::arguments(
        &config,
        "preview_profile_switch",
        fixture.input(json!({"profile":"modded"})),
    )
    .expect("preview");
    let switch = strings(&switch);
    assert_eq!(switch[..5], ["--game", GAME, "profile", "switch", "modded"]);
    let conflicts = strings(
        &tools::arguments(&config, "conflicts", fixture.input(json!({}))).expect("conflicts"),
    );
    assert!(!conflicts
        .iter()
        .any(|arg| arg == "--profile" || arg == "--dry-run"));
    for bad in ["--yes", "a/b", "a.b", ""] {
        let input = fixture.input(json!({"profile":bad}));
        assert!(
            tools::arguments(&config, "preview_profile_switch", input.clone()).is_err(),
            "{bad}"
        );
        assert!(
            tools::arguments(&config, "conflicts", input).is_err(),
            "{bad}"
        );
    }
    assert!(tools::arguments(&config, "preview_profile_switch", fixture.input(json!({}))).is_err());
    assert!(tools::arguments(
        &config,
        "profile_list",
        fixture.input(json!({"profile":"modded"}))
    )
    .is_err());
}

#[test]
fn registry_access_matches_list_known_and_annotations() {
    let all = names(true);
    let read = names(false);
    let read_names: Vec<&str> = read.iter().map(String::as_str).collect();
    let write: Vec<&str> = all
        .iter()
        .map(String::as_str)
        .filter(|name| !read_names.contains(name))
        .collect();
    assert_eq!(read.len(), 15);
    assert_eq!(write.len(), 5);
    let mut unique = all.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), all.len());
    for tool in listed(true) {
        let name = tool["name"].as_str().expect("name");
        assert!(tools::known(name, true), "{name}");
        let expected = if read_names.contains(&name) {
            json!({"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false})
        } else {
            json!({"readOnlyHint":false,"destructiveHint":true,"idempotentHint":false,"openWorldHint":false})
        };
        assert_eq!(tool["annotations"], expected, "{name}");
    }
    assert!(read_names
        .iter()
        .all(|name| tools::known(name, false) && tools::known(name, true)));
    assert!(write
        .iter()
        .all(|name| !tools::known(name, false) && tools::known(name, true)));
    assert!(!tools::known("unknown", true));
}

#[test]
fn schema_properties_and_required_fields_match_validation() {
    let fixture = Fixture::new();
    let writer = fixture.config(&["--allow-writes"]).expect("config");
    let tools = listed(true);
    assert_eq!(tools.len(), 20);
    let mut all_fields = BTreeSet::new();
    for tool in &tools {
        let schema = &tool["inputSchema"];
        assert_eq!(schema["type"], "object", "{tool}");
        assert_eq!(schema["additionalProperties"], false, "{tool}");
        let properties = schema["properties"].as_object().expect("properties");
        for field in schema["required"].as_array().expect("required") {
            let field = field.as_str().expect("field");
            assert!(properties.contains_key(field), "{tool} requires {field}");
        }
        all_fields.extend(properties.keys().cloned());
    }
    for tool in &tools {
        let name = tool["name"].as_str().expect("name");
        let properties = tool["inputSchema"]["properties"]
            .as_object()
            .expect("properties");
        let required: Vec<&str> = tool["inputSchema"]["required"]
            .as_array()
            .expect("required")
            .iter()
            .map(|field| field.as_str().expect("field"))
            .collect();
        let input = schema_input(tool, &fixture);
        assert!(
            tools::arguments(&writer, name, input.clone()).is_ok(),
            "{name} rejected valid schema input {input}"
        );
        for field in &required {
            let mut missing = input.clone();
            missing.as_object_mut().expect("object").remove(*field);
            assert!(
                tools::arguments(&writer, name, missing).is_err(),
                "{name} accepted missing required {field}"
            );
        }
        for field in properties.keys() {
            if !required.contains(&field.as_str()) {
                let mut missing = input.clone();
                missing.as_object_mut().expect("object").remove(field);
                assert!(
                    tools::arguments(&writer, name, missing).is_ok(),
                    "{name} rejected input without optional {field}"
                );
            }
        }
        let mut unknown = input.clone();
        unknown["unexpected"] = json!(true);
        assert!(
            tools::arguments(&writer, name, unknown).is_err(),
            "{name} accepted an unknown field"
        );
        for foreign in &all_fields {
            if properties.contains_key(foreign) {
                continue;
            }
            let mut extra = input.clone();
            extra[foreign.as_str()] = sample(foreign, &fixture);
            assert!(
                tools::arguments(&writer, name, extra).is_err(),
                "{name} accepted foreign field {foreign}"
            );
        }
    }
}
