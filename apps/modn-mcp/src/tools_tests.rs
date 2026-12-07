//! Approval, root and bucket-trust boundaries of the expanded tools (#251).

use crate::config::{Config, Options};
use crate::tools;
use clap::Parser;
use serde_json::{json, Value};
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
        .config(&["--allow-bucket", "community"])
        .expect("config");
    let preview = |selector: &str| {
        tools::arguments(
            &config,
            "preview_catalog_install",
            fixture.input(json!({"mod":selector})),
        )
    };
    assert!(preview("main/sample-game/example").is_ok());
    assert!(preview("community/sample-game/example").is_ok());
    for refused in [
        "other/sample-game/example",
        "community/other-game/example",
        "example",
        "sample-game/example",
        "community/sample-game/example/extra",
    ] {
        assert!(preview(refused).is_err(), "accepted {refused}");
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

fn annotations(name: &str) -> Value {
    let listed = tools::list(true);
    let tool = listed["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .find(|tool| tool["name"] == name)
        .unwrap_or_else(|| panic!("{name} is not listed"));
    tool["annotations"].clone()
}

#[test]
fn read_only_tools_advertise_read_only_annotations() {
    for name in tools::READ_TOOLS {
        assert_eq!(
            annotations(name),
            json!({"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true,"openWorldHint":false}),
            "{name}"
        );
    }
}

#[test]
fn write_tools_advertise_write_annotations() {
    for name in tools::WRITE_TOOLS {
        assert_eq!(
            annotations(name),
            json!({"readOnlyHint":false,"destructiveHint":true,"idempotentHint":false,"openWorldHint":false}),
            "{name}"
        );
    }
}

#[test]
fn every_listed_tool_declares_its_access() {
    let listed = tools::list(true);
    let names: Vec<&str> = listed["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .map(|tool| tool["name"].as_str().expect("name"))
        .collect();
    assert_eq!(
        names.len(),
        tools::READ_TOOLS.len() + tools::WRITE_TOOLS.len()
    );
    assert!(names.iter().all(|name| tools::known(name, true)));
}
