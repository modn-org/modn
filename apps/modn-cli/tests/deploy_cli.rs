#[path = "common/deploy.rs"]
mod deploy_support;

use deploy_support::{error_code, success, Fixture, Tool, GAME, OUTPUT};
use serde_json::Value;
use std::fs;

fn registered(declare_deploy: bool, tool: Tool) -> Fixture {
    let fixture = Fixture::new(declare_deploy);
    let output = fixture.register();
    assert!(
        output.status.success(),
        "registration failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    fixture.write_tool(tool);
    fixture
}

fn changed_action<'a>(result: &'a Value, name: &str) -> &'a str {
    let expected = format!("{OUTPUT}/{name}");
    let change = result["changed"]
        .as_array()
        .expect("changed array")
        .iter()
        .find(|change| change["path"].as_str() == Some(expected.as_str()))
        .expect("changed path");
    change["action"].as_str().expect("changed action")
}

fn diagnostic<'a>(report: &'a Value, code: &str) -> Option<&'a Value> {
    report["diagnostics"]
        .as_array()?
        .iter()
        .find(|entry| entry["code"].as_str() == Some(code))
}

#[test]
fn module_without_deploy_returns_deploy_unsupported() {
    let fixture = registered(false, Tool::Success);
    let output = fixture.output(&["--json", "deploy", GAME, "--yes"]);
    assert!(!output.status.success());
    assert_eq!(error_code(&output), "DEPLOY_UNSUPPORTED");
    fixture.assert_pre_state();
}

#[test]
fn deploy_requires_confirmation_and_dry_run_changes_nothing() {
    let fixture = registered(true, Tool::Success);
    let plan = fixture.output(&["deploy", GAME]);
    assert!(!plan.status.success());
    let stdout = String::from_utf8_lossy(&plan.stdout);
    assert!(
        stdout.contains("Deploying deploy-fixture-game with tools/redmod/bin/redMod.exe"),
        "{stdout}"
    );
    assert!(stdout.contains(&format!("Outputs: {OUTPUT}")), "{stdout}");
    assert!(
        String::from_utf8_lossy(&plan.stderr).contains("rerun with --yes"),
        "{}",
        String::from_utf8_lossy(&plan.stderr)
    );
    fixture.assert_pre_state();

    let dry = success(&fixture.output(&["--json", "deploy", GAME, "--dry-run"]));
    assert_eq!(dry["dry_run"], true);
    assert_eq!(dry["existing"][0]["path"], OUTPUT);
    assert_eq!(dry["existing"][0]["files"], 3);
    assert_eq!(dry["changed"].as_array().expect("changed").len(), 0);
    fixture.assert_pre_state();
    assert!(fixture.history().as_array().expect("history").is_empty());
}

#[test]
fn deploy_runs_the_real_tool_and_commits_the_diff() {
    let fixture = registered(true, Tool::Success);
    let result = fixture.deploy();
    let operation_id = result["operation_id"].as_str().expect("operation id");
    assert!(!operation_id.is_empty());
    assert_eq!(result["dry_run"], false);
    assert_eq!(result["snapshot"]["id"], operation_id);
    assert_eq!(result["snapshot"]["files"], 3);
    assert_eq!(result["exit"]["code"], 0);
    assert_eq!(result["changed"].as_array().expect("changed").len(), 4);
    assert_eq!(changed_action(&result, "one.txt"), "created");
    assert_eq!(changed_action(&result, "two.txt"), "created");
    assert_eq!(changed_action(&result, "replace.txt"), "replaced");
    assert_eq!(changed_action(&result, "obsolete.txt"), "deleted");
    fixture.assert_post_state();
    assert_eq!(
        fixture.count("SELECT COUNT(*) FROM generated_files"),
        4,
        "every current output file is recorded as generated"
    );
    assert_eq!(
        fixture.count("SELECT COUNT(*) FROM history_operations WHERE kind='deploy'"),
        1
    );
    assert_eq!(
        fixture.count("SELECT COUNT(*) FROM pending_transactions"),
        0
    );
    assert_eq!(fixture.history()[0]["id"], operation_id);
}

#[test]
fn history_renders_deploy_operations() {
    let fixture = registered(true, Tool::Success);
    fixture.deploy();
    let human = fixture.output(&["history"]);
    assert!(human.status.success());
    let text = String::from_utf8_lossy(&human.stdout);
    assert!(text.contains("deploy (4 files)"), "{text}");
    let history = fixture.history();
    assert_eq!(history[0]["kind"], "deploy");
    assert_eq!(history[0]["packages"][0]["mod_id"], "deploy");
    assert_eq!(
        history[0]["packages"][0]["files"]
            .as_array()
            .expect("files")
            .len(),
        4
    );
    assert!(history[0].get("undoes").is_none());
}

#[test]
fn scan_and_doctor_report_generated_files_and_drift() {
    let fixture = registered(true, Tool::Success);
    fixture.deploy();
    let scan = success(&fixture.output(&["--json", "scan"]));
    let prefix = format!("{OUTPUT}/");
    let mods: Vec<&Value> = scan["mods"]
        .as_array()
        .expect("mods")
        .iter()
        .filter(|entry| {
            entry["relative_path"]
                .as_str()
                .is_some_and(|path| path.starts_with(&prefix))
        })
        .collect();
    assert_eq!(mods.len(), 4, "{scan}");
    for entry in mods {
        assert_eq!(entry["generated"], true, "{entry}");
        assert_eq!(entry["managed"], false, "{entry}");
    }
    let human = fixture.output(&["doctor"]);
    assert!(
        human.status.success(),
        "{}",
        String::from_utf8_lossy(&human.stderr)
    );
    assert!(
        String::from_utf8_lossy(&human.stdout).contains("Detected unmanaged entries: 0"),
        "{}",
        String::from_utf8_lossy(&human.stdout)
    );
    let doctor = success(&fixture.output(&["--json", "doctor"]));
    assert!(diagnostic(&doctor, "UNMANAGED_CONTENT").is_none());
    assert!(diagnostic(&doctor, "GENERATED_FILE_DRIFT").is_none());

    fs::write(fixture.output_path("one.txt"), b"edited").expect("edit generated file");
    let edited = success(&fixture.output(&["--json", "doctor"]));
    assert!(diagnostic(&edited, "GENERATED_FILE_DRIFT").is_some());

    fs::remove_file(fixture.output_path("two.txt")).expect("delete generated file");
    let deleted = success(&fixture.output(&["--json", "doctor"]));
    let drift = diagnostic(&deleted, "GENERATED_FILE_DRIFT").expect("drift after deletion");
    assert!(
        drift["message"]
            .as_str()
            .expect("drift message")
            .contains("missing"),
        "{drift}"
    );
}

#[test]
fn failed_and_timed_out_deploys_restore_the_pre_run_outputs() {
    let failed = registered(true, Tool::Fail);
    let output = failed.output(&["--json", "deploy", GAME, "--yes"]);
    assert!(!output.status.success());
    assert_eq!(error_code(&output), "DEPLOY_FAILED");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("exited with code 3"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    failed.assert_pre_state();
    assert!(failed.history().as_array().expect("history").is_empty());

    let timed = registered(true, Tool::Hang);
    let output = timed.output(&["--json", "deploy", GAME, "--yes", "--timeout", "1"]);
    assert!(!output.status.success());
    assert_eq!(error_code(&output), "DEPLOY_FAILED");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("timed out after 1 seconds"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    timed.assert_pre_state();
    assert!(timed.history().as_array().expect("history").is_empty());
}

#[test]
fn cancel_stops_the_running_tool_and_restores_outputs() {
    let fixture = registered(true, Tool::Cancel);
    let output = fixture.cancel_deploy();
    assert!(!output.status.success());
    assert_eq!(error_code(&output), "CANCELLED");
    fixture.assert_pre_state();
    assert!(!fixture.output_path("cancel-sentinel.txt").exists());
    assert!(!fixture.output_path("after-cancel.txt").exists());
    assert!(fixture.history().as_array().expect("history").is_empty());
}

#[test]
fn undo_dry_run_and_real_undo_restore_the_bytes() {
    let fixture = registered(true, Tool::Success);
    let operation_id = fixture.deploy()["operation_id"]
        .as_str()
        .expect("operation id")
        .to_owned();
    let dry = success(&fixture.output(&["--json", "undo", &operation_id, "--dry-run"]));
    assert_eq!(dry["dry_run"], true);
    assert_eq!(dry["undo"], operation_id.as_str());
    assert_eq!(dry["changes"].as_array().expect("changes").len(), 4);
    fixture.assert_post_state();

    let undone = success(&fixture.output(&["--json", "undo", &operation_id, "--yes"]));
    assert_eq!(undone["undo"], operation_id.as_str());
    assert_eq!(undone["changed"].as_array().expect("changed").len(), 4);
    fixture.assert_pre_state();

    let undo_id = undone["operation_id"]
        .as_str()
        .expect("undo operation id")
        .to_owned();
    let restored = success(&fixture.output(&["--json", "undo", &undo_id, "--yes"]));
    assert!(restored["operation_id"].is_string());
    fixture.assert_post_state();
}

#[test]
fn undo_refuses_external_edits() {
    let fixture = registered(true, Tool::Success);
    let operation_id = fixture.deploy()["operation_id"]
        .as_str()
        .expect("operation id")
        .to_owned();
    fs::write(fixture.output_path("one.txt"), b"external-edit").expect("external edit");
    let refused = fixture.output(&["--json", "undo", &operation_id, "--yes"]);
    assert!(!refused.status.success());
    assert_eq!(error_code(&refused), "UNDO_CONFLICT");
    assert_eq!(
        fs::read(fixture.output_path("one.txt")).expect("edited file"),
        b"external-edit"
    );
    assert_eq!(fixture.history().as_array().expect("history").len(), 1);
}

#[test]
fn undo_refuses_a_pruned_snapshot() {
    let fixture = registered(true, Tool::Create(vec!["d1.txt".to_owned()]));
    let first = fixture.deploy()["operation_id"]
        .as_str()
        .expect("first operation id")
        .to_owned();
    for name in ["d2.txt", "d3.txt", "d4.txt"] {
        fixture.write_tool(Tool::Create(vec![name.to_owned()]));
        fixture.deploy();
    }
    assert!(
        !fixture.snapshot(&first).exists(),
        "the oldest snapshot must be pruned after four deploys"
    );
    let refused = fixture.output(&["--json", "undo", &first, "--dry-run"]);
    assert!(!refused.status.success());
    assert_eq!(error_code(&refused), "DEPLOY_SNAPSHOT_MISSING");
}

#[test]
fn recover_rolls_back_a_pending_deploy() {
    let fixture = registered(true, Tool::Success);
    let operation_id = fixture.deploy()["operation_id"]
        .as_str()
        .expect("operation id")
        .to_owned();
    fs::write(fixture.output_path("one.txt"), b"interrupted").expect("simulate partial output");
    fs::remove_file(fixture.output_path("keep.txt")).expect("simulate partial output");
    fixture.simulate_pending_deploy(&operation_id);

    let recovered = success(&fixture.output(&["--json", "recover", "--yes"]));
    assert_eq!(recovered["recovered"], 1);
    fixture.assert_pre_state();
    assert!(!fixture.snapshot(&operation_id).exists());
    assert_eq!(
        fixture.count("SELECT COUNT(*) FROM pending_transactions"),
        0
    );
    assert_eq!(fixture.count("SELECT COUNT(*) FROM pending_deploys"), 0);
}
