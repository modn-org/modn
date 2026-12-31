use super::*;
use std::sync::atomic::Ordering;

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
    let log = std::fs::read_to_string(super::diagnostics_log::path(&backend.state)).expect("log");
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
fn auth_failures_and_nexus_keys_never_reach_the_diagnostics_log() {
    #[cfg(windows)]
    let status = std::process::Command::new("cmd")
        .args(["/C", "exit 1"])
        .status()
        .expect("exit status");
    #[cfg(not(windows))]
    let status = std::process::Command::new("sh")
        .args(["-c", "exit 1"])
        .status()
        .expect("exit status");

    let secret = "NEXUS-SECRET-KEY-987654321";
    let error = BackendError::refused(
        status,
        None,
        None,
        Vec::new(),
        format!("unexpected auth failure: {secret}").as_bytes(),
    );
    let backend = test_backend();
    std::fs::create_dir_all(&backend.state).expect("state");
    backend.log_error(&args(&["auth", "nexus", "login"]), &error);
    let log = std::fs::read_to_string(super::diagnostics_log::path(&backend.state)).expect("log");
    let _ = std::fs::remove_dir_all(&backend.state);
    assert!(
        !log.contains(secret),
        "log.txt must never contain a Nexus key"
    );
    assert_eq!(
        redact_env_secret(&format!("failed with {secret}"), Some(secret)),
        "failed with [REDACTED]"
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
    let kept = serde_json::json!({"operations": [], "kept_settings": ["config/a.cfg"]});
    assert!(plan(kept).reviewable());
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

#[test]
fn empty_and_relative_folders_do_not_select_the_data_home() {
    let home = std::env::temp_dir();
    for bad in ["", "relative"] {
        let found = config::data_home_in(|name| match name {
            "HOME" => Some(home.clone().into()),
            _ => Some(bad.into()),
        });
        let expected = cfg!(not(windows)).then(|| home.join(".local/state"));
        assert_eq!(found, expected);
        assert_eq!(config::data_home_in(|_| Some(bad.into())), None);
    }
}

fn scratch_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "modn-desktop-{label}-{}-{}",
        std::process::id(),
        SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

#[test]
fn defaults_resolve_sibling_modn_exe_and_local_app_data_state() {
    let root = scratch_dir("defaults");
    let bin_dir = root.join("bin");
    let local_app_data = root.join("local");
    fs::create_dir_all(&bin_dir).expect("bin dir");
    fs::create_dir_all(&local_app_data).expect("local dir");
    let sibling_exe = bin_dir.join(config::CLI_FILE);
    fs::write(&sibling_exe, b"stub").expect("sibling modn.exe");

    let backend = config::parse_args_with(
        Vec::<OsString>::new(),
        config::LaunchDefaults {
            exe_dir: Some(&bin_dir),
            data_home: Some(&local_app_data),
        },
    )
    .expect("resolve sibling modn.exe and default state");
    assert_eq!(
        backend.binary,
        fs::canonicalize(&sibling_exe).expect("canonical exe")
    );
    assert_eq!(backend.state, local_app_data.join("modn"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn omitted_state_dir_falls_back_to_data_dir_before_local_app_data() {
    let root = scratch_dir("data-default");
    let bin_dir = root.join("bin");
    let data_dir = root.join("custom-data");
    let local_app_data = root.join("local");
    fs::create_dir_all(&bin_dir).expect("bin dir");
    fs::create_dir_all(&data_dir).expect("data dir");
    fs::write(bin_dir.join(config::CLI_FILE), b"stub").expect("sibling modn.exe");

    let backend = config::parse_args_with(
        args(&["--data-dir", &data_dir.to_string_lossy()]),
        config::LaunchDefaults {
            exe_dir: Some(&bin_dir),
            data_home: Some(&local_app_data),
        },
    )
    .expect("resolve state under --data-dir");
    assert_eq!(backend.data.as_deref(), Some(data_dir.as_path()));
    assert_eq!(backend.state, data_dir.join("modn"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn missing_sibling_backend_or_missing_relative_local_app_data_refuses_clearly() {
    let root = scratch_dir("missing-defaults");
    let empty_bin = root.join("empty-bin");
    let populated_bin = root.join("populated-bin");
    let local_app_data = root.join("local");
    fs::create_dir_all(&empty_bin).expect("empty bin dir");
    fs::create_dir_all(&populated_bin).expect("populated bin dir");
    fs::write(populated_bin.join(config::CLI_FILE), b"stub").expect("sibling modn.exe");

    let no_exe_dir = config::parse_args_with(
        Vec::<OsString>::new(),
        config::LaunchDefaults {
            exe_dir: None,
            data_home: Some(&local_app_data),
        },
    )
    .expect_err("missing exe dir must refuse");
    assert!(format!("{no_exe_dir:#}").contains("next to the Modn Desktop program"));

    let missing_sibling = config::parse_args_with(
        Vec::<OsString>::new(),
        config::LaunchDefaults {
            exe_dir: Some(&empty_bin),
            data_home: Some(&local_app_data),
        },
    )
    .expect_err("missing sibling modn.exe must refuse");
    assert!(format!("{missing_sibling:#}").contains("next to the Modn Desktop program"));

    let missing_local = config::parse_args_with(
        Vec::<OsString>::new(),
        config::LaunchDefaults {
            exe_dir: Some(&populated_bin),
            data_home: None,
        },
    )
    .expect_err("missing LOCALAPPDATA must refuse");
    assert!(format!("{missing_local:#}").contains(" is not set"));

    let relative_local = config::parse_args_with(
        Vec::<OsString>::new(),
        config::LaunchDefaults {
            exe_dir: Some(&populated_bin),
            data_home: Some(Path::new("relative-local")),
        },
    )
    .expect_err("relative LOCALAPPDATA must refuse");
    assert!(format!("{relative_local:#}").contains(" is not set"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn explicit_args_override_defaults_and_silent_flag_is_bare() {
    let root = scratch_dir("override-defaults");
    let default_bin = root.join("default-bin");
    let custom_bin = root.join("custom-bin");
    let default_local = root.join("default-local");
    let custom_state = root.join("custom-state");
    fs::create_dir_all(&default_bin).expect("default bin dir");
    fs::create_dir_all(&custom_bin).expect("custom bin dir");
    fs::write(default_bin.join(config::CLI_FILE), b"default").expect("default modn.exe");
    let custom_exe = custom_bin.join("custom-modn.exe");
    fs::write(&custom_exe, b"custom").expect("custom modn.exe");

    let list = vec![
        OsString::from("--unregister-nxm-handler"),
        OsString::from(SILENT_FLAG),
        OsString::from("--backend"),
        custom_exe.clone().into_os_string(),
        OsString::from("--state-dir"),
        custom_state.clone().into_os_string(),
    ];
    assert!(has_silent_flag(&list));
    assert!(!has_silent_flag(&args(&["--default-theme"])));

    let backend = config::parse_args_with(
        list,
        config::LaunchDefaults {
            exe_dir: Some(&default_bin),
            data_home: Some(&default_local),
        },
    )
    .expect("explicit args override defaults");
    assert_eq!(
        backend.binary,
        fs::canonicalize(&custom_exe).expect("canonical custom exe")
    );
    assert_eq!(backend.state, custom_state);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn dev_launch_profile_isolates_identifier_title_and_default_state_dir() {
    assert_eq!(LaunchProfile::from_args(&[]), LaunchProfile::Standard);
    assert_eq!(LaunchProfile::Standard.identifier(), None);
    assert_eq!(LaunchProfile::Standard.window_title(), "Modn");
    assert_eq!(LaunchProfile::Standard.state_dir_name(), "modn");
    assert!(!LaunchProfile::Standard.is_dev());

    let dev = LaunchProfile::from_args(&args(&["--backend", "modn.exe", DEV_FLAG]));
    assert_eq!(dev, LaunchProfile::Dev);
    assert_eq!(dev.identifier(), Some("org.modn.desktop.dev"));
    assert_eq!(dev.window_title(), "Modn (Dev)");
    assert_eq!(dev.state_dir_name(), "modn-dev");
    assert!(dev.is_dev());

    let root = scratch_dir("dev-defaults");
    let bin_dir = root.join("bin");
    let local_app_data = root.join("local");
    let custom_state = root.join("custom-dev-state");
    fs::create_dir_all(&bin_dir).expect("bin dir");
    fs::create_dir_all(&local_app_data).expect("local dir");
    fs::write(bin_dir.join(config::CLI_FILE), b"stub").expect("sibling modn.exe");

    let backend = config::parse_args_with(
        args(&[DEV_FLAG]),
        config::LaunchDefaults {
            exe_dir: Some(&bin_dir),
            data_home: Some(&local_app_data),
        },
    )
    .expect("dev defaults resolve isolated modn-dev state");
    assert_eq!(backend.state, local_app_data.join("modn-dev"));

    let explicit = config::parse_args_with(
        vec![
            OsString::from(DEV_FLAG),
            OsString::from("--state-dir"),
            custom_state.clone().into_os_string(),
        ],
        config::LaunchDefaults {
            exe_dir: Some(&bin_dir),
            data_home: Some(&local_app_data),
        },
    )
    .expect("explicit state-dir overrides dev default");
    assert_eq!(explicit.state, custom_state);

    let _ = fs::remove_dir_all(&root);
}
