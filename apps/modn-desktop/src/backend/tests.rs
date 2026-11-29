use super::*;

fn test_backend() -> Backend {
    Backend {
        binary: PathBuf::from(r"C:\modn-test\missing-backend.exe"),
        state: std::env::temp_dir().join(format!(
            "modn-desktop-backend-state-{}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        )),
        data: None,
        modules: None,
        evidence: None,
        inactivity_timeout: None,
    }
}

fn test_game() -> Game {
    Game {
        game_id: "fixture".into(),
        path: PathBuf::from(r"C:\modn-test\game"),
    }
}

#[test]
fn install_refuses_a_blocked_plan_before_reading_the_archive() {
    let review = Review {
        game: test_game(),
        archive: PathBuf::from(r"C:\modn-test\missing.zip"),
        digest: Vec::new(),
        plan: plan(
            serde_json::json!({"status": "blocked", "blockers": [{"code": "X", "message": "x"}]}),
        ),
    };
    assert!(test_backend().install(&review).is_err());
}

#[test]
fn games_and_uninstall_fail_closed_when_the_backend_is_missing() {
    let backend = test_backend();
    assert!(backend.games().is_err());
    assert!(backend.uninstall(&test_game(), "package").is_err());
}

#[test]
fn a_failure_the_cli_cannot_report_is_logged() {
    let backend = test_backend();
    std::fs::create_dir_all(&backend.state).expect("state");
    assert!(backend.call(&args(&["--json", "doctor"])).is_err());
    let log = std::fs::read_to_string(super::failure_log::path(&backend.state)).expect("log");
    let _ = std::fs::remove_dir_all(&backend.state);
    let entry: serde_json::Value = serde_json::from_str(log.trim()).expect("one JSON line");
    assert_eq!(entry["source"], "desktop");
    assert_eq!(entry["code"], "BACKEND_FAILED");
    assert_eq!(entry["operation"], "doctor");
    assert!(
        entry["details"]
            .as_str()
            .is_some_and(|details| details.starts_with("Cannot start configured backend"))
    );
}

#[test]
fn inactivity_timeout_is_recorded() {
    let backend = test_backend().with_inactivity_timeout(Duration::from_millis(5));
    assert_eq!(backend.inactivity_timeout, Some(Duration::from_millis(5)));
}

#[test]
fn the_logged_operation_skips_global_option_values() {
    assert_eq!(
        operation(&args(&["--game", "balatro", "install", "--yes"])),
        "install"
    );
    assert_eq!(
        operation(&args(&[
            "--state-dir",
            r"C:\state",
            "--data-dir",
            r"C:\data",
            "--module-dir",
            r"C:\modules",
            "doctor"
        ])),
        "doctor"
    );
    assert_eq!(operation(&args(&["--json"])), "unknown");
    assert_eq!(operation(&args(&["--game"])), "unknown");
}

fn args(list: &[&str]) -> Vec<OsString> {
    list.iter().map(|value| OsString::from(*value)).collect()
}

fn launch_args() -> Vec<OsString> {
    let state = std::env::temp_dir().join(format!(
        "modn-desktop-args-{}-{}",
        std::process::id(),
        SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ));
    vec![
        "--backend".into(),
        std::env::current_exe()
            .expect("the test executable")
            .into_os_string(),
        "--state-dir".into(),
        state.into_os_string(),
    ]
}

#[test]
fn the_default_theme_flag_is_found_anywhere_in_the_arguments() {
    assert!(has_default_theme_flag(&args(&["--default-theme"])));
    assert!(has_default_theme_flag(&args(&[
        "--backend",
        "backend.exe",
        "--default-theme",
        "--state-dir",
        "state"
    ])));
    assert!(!has_default_theme_flag(&args(&[
        "--backend",
        "backend.exe"
    ])));
    assert!(!has_default_theme_flag(&[]));
}

#[test]
fn launch_arguments_without_the_flag_build_the_backend() {
    let backend = Backend::parse_args(launch_args()).expect("valid launch arguments");
    assert!(backend.binary.is_file());
    assert!(backend.state.is_absolute());
    assert!(backend.data.is_none());
    assert!(backend.modules.is_none());
    assert!(backend.evidence.is_none());
}

#[test]
fn launch_arguments_with_the_flag_build_the_same_backend() {
    let plain = launch_args();
    let mut flagged = plain.clone();
    flagged.push(DEFAULT_THEME_FLAG.into());
    let plain = Backend::parse_args(plain).expect("valid launch arguments");
    let flagged = Backend::parse_args(flagged).expect("the flag is skipped");
    assert_eq!(flagged.binary, plain.binary);
    assert_eq!(flagged.state, plain.state);
}

#[test]
fn the_flag_between_options_does_not_consume_the_next_path() {
    let mut list = launch_args();
    list.insert(2, DEFAULT_THEME_FLAG.into());
    let backend = Backend::parse_args(list).expect("valid launch arguments");
    assert!(backend.binary.is_file());
    assert!(backend.state.is_absolute());
}

#[test]
fn the_flag_takes_no_value_so_a_following_argument_is_unknown() {
    let state = std::env::temp_dir().join("modn-desktop-args-value");
    let list = vec![
        OsString::from("--backend"),
        std::env::current_exe()
            .expect("the test executable")
            .into_os_string(),
        OsString::from(DEFAULT_THEME_FLAG),
        OsString::from("extra"),
        state.clone().into_os_string(),
        OsString::from("--state-dir"),
        state.into_os_string(),
    ];
    let error = Backend::parse_args(list).expect_err("the flag takes no value");
    assert!(format!("{error:#}").contains("Unknown option"));
}

fn plan(overrides: Value) -> PlanDocument {
    let mut value = serde_json::json!({
        "archive_blake3": "a".repeat(64),
        "status": "reviewable",
        "metadata_only": true,
        "blockers": [],
        "operations": [{"source": "plugins/demo.plugin", "destination": "addons/demo.plugin"}],
        "review_identity": "1".repeat(64),
    });
    for (key, field) in overrides.as_object().expect("override object") {
        value[key] = field.clone();
    }
    PlanDocument::decode(value).expect("a valid plan document")
}

#[test]
fn only_complete_operations_in_unblocked_metadata_plans_enable_install() {
    assert!(plan(serde_json::json!({})).reviewable());
    for operations in [
        serde_json::json!([]),
        serde_json::json!([{"source":"", "destination":"addons/demo.plugin"}]),
        serde_json::json!([{"source":"plugins/demo.plugin", "destination":" "}]),
    ] {
        let malformed = plan(serde_json::json!({"operations": operations}));
        assert!(!malformed.reviewable(), "operations: {malformed:?}");
    }
    for overrides in [
        serde_json::json!({"blockers": [{"code": "X", "message": "approval required"}]}),
        serde_json::json!({"status": "blocked"}),
        serde_json::json!({"metadata_only": false}),
    ] {
        assert!(!plan(overrides.clone()).reviewable(), "{overrides}");
    }
}

#[test]
fn a_malformed_plan_is_refused_at_decode() {
    for operations in [
        serde_json::json!([{}]),
        serde_json::json!([null]),
        serde_json::json!([{"source":"plugins/demo.plugin"}]),
        serde_json::json!([{"source":1, "destination":"addons/demo.plugin"}]),
    ] {
        let mut value = serde_json::to_value(plan(serde_json::json!({}))).expect("encode");
        value["operations"] = operations;
        assert!(PlanDocument::decode(value).is_err());
    }
    assert!(PlanDocument::decode(serde_json::json!({})).is_err());
    assert!(PlanDocument::decode(serde_json::json!({"blockers": null})).is_err());
}

#[test]
fn a_clicked_nxm_link_argument_is_skipped() {
    let mut list = launch_args();
    list.push("nxm://cyberpunk2077/mods/1/files/2?key=k&expires=9".into());
    let backend = Backend::parse_args(list).expect("the link is skipped");
    assert!(backend.binary.is_file());
    let mut list = launch_args();
    list.push("NXM://a b".into());
    Backend::parse_args(list).expect("a malformed link does not block the launch");
    let mut list = launch_args();
    list.push("https://example.com".into());
    assert!(
        Backend::parse_args(list).is_err(),
        "another scheme stays unknown"
    );
}

#[test]
fn the_nxm_handler_flags_take_no_value() {
    for flag in NXM_HANDLER_FLAGS {
        let mut list = launch_args();
        list.insert(0, flag.into());
        let backend = Backend::parse_args(list).expect("the flag is skipped");
        assert!(backend.state.is_absolute());
    }
}
