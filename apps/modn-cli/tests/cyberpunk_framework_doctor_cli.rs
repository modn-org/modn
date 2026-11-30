#[path = "support/main_bucket.rs"]
mod main_bucket;
use serde_json::Value;
use std::fs;
use std::path::Path;

fn write(game: &Path, path: &str) {
    write_text(game, path, "framework fixture, not compatibility proof");
}

fn write_text(game: &Path, path: &str, text: &str) {
    let target = game.join(path);
    fs::create_dir_all(target.parent().expect("parent")).expect("parent");
    fs::write(target, text).expect("file");
}

fn ok(state: &Path, args: &[&str]) -> Value {
    let response = main_bucket::command(env!("CARGO_BIN_EXE_modn"))
        .args(["--game", "cyberpunk-2077", "--json", "--state-dir"])
        .arg(state)
        .args(args)
        .output()
        .expect("CLI");
    assert!(
        response.status.success(),
        "{}",
        String::from_utf8_lossy(&response.stderr)
    );
    serde_json::from_slice(&response.stdout).expect("JSON")
}

fn codes(doctor: &Value) -> Vec<String> {
    doctor["diagnostics"]
        .as_array()
        .expect("diagnostics")
        .iter()
        .map(|item| item["code"].as_str().expect("code").to_owned())
        .collect()
}

#[test]
fn doctor_reports_missing_red4ext_and_cet_loaders_and_scan_signals_codeware() {
    let temp = tempfile::tempdir().expect("fixture");
    let game = temp.path().join("game");
    let state = temp.path().join("state");
    write(&game, "bin/x64/Cyberpunk2077.exe");
    write(&game, "red4ext/plugins/Codeware/Codeware.dll");
    write(
        &game,
        "bin/x64/plugins/cyber_engine_tweaks/mods/Manual/init.lua",
    );
    main_bucket::seed_state(&state);
    let path = game.to_str().expect("game");

    let scan = ok(&state, &["scan", "--path", path]);
    let signals: Vec<&str> = scan["framework_signals"]
        .as_array()
        .expect("signals")
        .iter()
        .map(|signal| signal["name"].as_str().expect("name"))
        .collect();
    assert!(signals.contains(&"Codeware"), "{scan}");
    let missing = codes(&ok(&state, &["doctor", "--path", path]));
    for code in ["RED4EXT_NOT_INSTALLED", "CET_NOT_INSTALLED"] {
        assert!(
            missing.iter().any(|item| item == code),
            "{code}: {missing:?}"
        );
    }

    write(&game, "red4ext/RED4ext.dll");
    write(&game, "bin/x64/plugins/cyber_engine_tweaks.asi");
    let present = codes(&ok(&state, &["doctor", "--path", path]));
    for code in ["RED4EXT_NOT_INSTALLED", "CET_NOT_INSTALLED"] {
        assert!(
            !present.iter().any(|item| item == code),
            "{code}: {present:?}"
        );
    }
    assert!(present.iter().any(|item| item == "UNMANAGED_CONTENT"));
}

#[test]
fn doctor_warns_when_a_script_imports_codeware_that_is_absent() {
    let temp = tempfile::tempdir().expect("fixture");
    let game = temp.path().join("game");
    let state = temp.path().join("state");
    write(&game, "bin/x64/Cyberpunk2077.exe");
    write_text(
        &game,
        "r6/scripts/Optional/optional.reds",
        "@if(ModuleExists(\"Codeware\"))
import Codeware.UI.*
",
    );
    write_text(
        &game,
        "r6/scripts/Plain/plain.reds",
        "public func Plain() {}
",
    );
    main_bucket::seed_state(&state);
    let path = game.to_str().expect("game");
    let optional = ok(&state, &["doctor", "--path", path]);
    assert!(!codes(&optional)
        .iter()
        .any(|item| item == "CODEWARE_NOT_INSTALLED"));

    write_text(
        &game,
        "r6/scripts/Needs/needs.reds",
        "module Needs
import Codeware.*
",
    );
    let missing = ok(&state, &["doctor", "--path", path]);
    let warning = missing["diagnostics"]
        .as_array()
        .expect("diagnostics")
        .iter()
        .find(|item| item["code"] == "CODEWARE_NOT_INSTALLED")
        .unwrap_or_else(|| panic!("no Codeware warning: {missing}"));
    assert!(
        warning["message"]
            .as_str()
            .is_some_and(|text| text.contains("r6/scripts/Needs/needs.reds")),
        "{warning}"
    );

    write(&game, "red4ext/plugins/Codeware/Codeware.dll");
    let present = ok(&state, &["doctor", "--path", path]);
    assert!(!codes(&present)
        .iter()
        .any(|item| item == "CODEWARE_NOT_INSTALLED"));
}
