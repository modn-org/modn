use super::domain::{CliQuery, CliWrite, HostOp, NxmOp, ThemeOp};
use super::{COMMANDS, ensure_not_cancelled, progress_payload, with_operation_id};
use crate::app::state::Runs;
use crate::backend::ProgressEvent;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn read_path(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("cannot read {path:?}: {error}"))
}

fn read(relative: &str) -> String {
    read_path(&Path::new(env!("CARGO_MANIFEST_DIR")).join(relative))
}

fn api_sources() -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/js");
    let mut paths = vec![root.join("api.js")];
    let mut domains: Vec<PathBuf> = fs::read_dir(root.join("api"))
        .expect("the API domain module directory")
        .map(|entry| entry.expect("an API domain module entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "js"))
        .collect();
    domains.sort();
    paths.extend(domains);
    paths.iter().map(|path| read_path(path)).collect()
}

fn sorted(mut names: Vec<String>) -> Vec<String> {
    names.sort();
    names.dedup();
    names
}

fn contract() -> Vec<String> {
    sorted(COMMANDS.iter().map(|name| (*name).to_string()).collect())
}

#[test]
fn command_contract_has_no_duplicates() {
    assert_eq!(contract().len(), COMMANDS.len());
    assert_eq!(COMMANDS.len(), 5);
}

#[test]
fn capability_lists_exactly_the_registered_commands() {
    let capability: Value =
        serde_json::from_str(&read("capabilities/default.json")).expect("valid capability");
    let permissions = capability["permissions"]
        .as_array()
        .expect("permissions array");
    let mut allowed = Vec::new();
    let mut core = 0;
    for permission in permissions {
        let permission = permission.as_str().expect("permission string");
        let lower = permission.to_ascii_lowercase();
        for prefix in ["dialog:", "fs:", "shell:", "http:"] {
            assert!(
                !lower.starts_with(prefix),
                "capability must not grant {permission}"
            );
        }
        if permission == "core:default" {
            core += 1;
            continue;
        }
        let name = permission
            .strip_prefix("allow-")
            .unwrap_or_else(|| panic!("capability grants unexpected {permission}"));
        allowed.push(name.replace('-', "_"));
    }
    assert_eq!(core, 1, "capability must grant core:default once");
    assert_eq!(sorted(allowed), contract());
}

#[test]
fn app_registers_exactly_the_command_contract() {
    let source = read("src/app.rs");
    let marker = "generate_handler![";
    let start = source.find(marker).expect("app registers handlers") + marker.len();
    let end = source[start..]
        .find(']')
        .map(|offset| start + offset)
        .expect("handler list ends");
    let registered = source[start..end]
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            entry
                .rsplit("::")
                .next()
                .expect("a command path has a name")
                .to_string()
        })
        .collect();
    assert_eq!(sorted(registered), contract());
}

#[test]
fn build_manifest_lists_exactly_the_command_contract() {
    let source = read("build.rs");
    let marker = "const COMMANDS: &[&str] = &[";
    let start = source.find(marker).expect("build manifest lists commands") + marker.len();
    let end = source[start..]
        .find("];")
        .map(|offset| start + offset)
        .expect("manifest list ends");
    let listed = source[start..end]
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_string)
        .collect();
    assert_eq!(sorted(listed), contract());
}

#[test]
fn webview_api_invokes_exactly_the_registered_commands() {
    let source = api_sources();
    let mut invoked = Vec::new();
    let mut rest = source.as_str();
    while let Some(index) = rest.find("invoke('") {
        let after = &rest[index + "invoke('".len()..];
        let Some(end) = after.find('\'') else {
            break;
        };
        invoked.push(after[..end].to_string());
        rest = &after[end..];
    }
    assert_eq!(sorted(invoked), contract());
}

#[test]
fn every_request_of_the_webview_parses() {
    let requests: Vec<Value> = serde_json::from_str(include_str!(
        "../../../tests/js/support/webview-requests.json"
    ))
    .expect("fixture");
    assert!(requests.len() > 60, "{} requests", requests.len());
    for mut entry in requests {
        let request = entry["request"].take();
        let problem = match entry["command"].as_str() {
            Some("cli_query") => serde_json::from_value::<CliQuery>(request.clone()).err(),
            Some("cli_write") => serde_json::from_value::<CliWrite>(request.clone()).err(),
            Some("host") => serde_json::from_value::<HostOp>(request.clone()).err(),
            Some("nxm") => serde_json::from_value::<NxmOp>(request.clone()).err(),
            Some("theme") => serde_json::from_value::<ThemeOp>(request.clone()).err(),
            other => panic!("unknown command {other:?}"),
        };
        assert!(problem.is_none(), "{request}: {problem:?}");
    }
}

#[test]
fn domain_enums_reject_unknown_ops_and_unknown_fields() {
    serde_json::from_value::<CliQuery>(json!({"op": "list_games"})).expect("valid query");
    assert!(serde_json::from_value::<CliQuery>(json!({"op": "unknown_op"})).is_err());
    assert!(
        serde_json::from_value::<CliQuery>(json!({"op": "list_games", "extra": true})).is_err()
    );
    assert!(
        serde_json::from_value::<CliQuery>(json!({
            "op": "list_installations",
            "gameId": "balatro",
            "extra": true
        }))
        .is_err()
    );

    serde_json::from_value::<CliWrite>(json!({
        "op": "undo",
        "operationId": "op-1",
        "approvals": {"allowNativeInjector": true, "allowExecutables": ["tools/a.exe"]}
    }))
    .expect("valid write");
    assert!(
        serde_json::from_value::<CliWrite>(json!({
            "op": "undo",
            "operationId": "op-1",
            "extra": 1
        }))
        .is_err()
    );

    serde_json::from_value::<ThemeOp>(json!({"op": "import"})).expect("valid theme op");
    assert!(serde_json::from_value::<ThemeOp>(json!({"op": "import", "extra": 1})).is_err());

    serde_json::from_value::<NxmOp>(json!({"op": "take_links"})).expect("valid nxm op");
    assert!(serde_json::from_value::<NxmOp>(json!({"op": "take_links", "extra": 1})).is_err());
    serde_json::from_value::<NxmOp>(json!({
        "op": "plan_direct",
        "handle": "nxm-1",
        "installation": {"gameId": "balatro", "path": "C:/game"}
    }))
    .expect("valid direct plan op");
    assert!(
        serde_json::from_value::<NxmOp>(json!({
            "op": "plan_direct",
            "handle": "nxm-1",
            "installation": {"gameId": "balatro", "path": "C:/game"},
            "link": "nxm://example/mods/1/files/2?key=secret&expires=9"
        }))
        .is_err()
    );
    serde_json::from_value::<CliWrite>(json!({
        "op": "install_nxm_direct",
        "installation": {"gameId": "balatro", "path": "C:/game"},
        "nxm": "nxm-1",
        "approvals": {"allowNativeInjector": false, "allowExecutables": []},
        "selections": null
    }))
    .expect("valid direct install write");
    assert!(
        serde_json::from_value::<CliWrite>(json!({
            "op": "install_nxm_direct",
            "installation": {"gameId": "balatro", "path": "C:/game"},
            "nxm": "nxm-1",
            "archive": "C:/mod.zip"
        }))
        .is_err()
    );

    let game = json!({"gameId": "balatro", "path": "C:/game"});
    for installation in [Value::Null, game] {
        let op = json!({"op": "copy_diagnostics", "installation": installation});
        serde_json::from_value::<HostOp>(op).expect("valid host op");
    }
    assert!(
        serde_json::from_value::<HostOp>(json!({"op": "copy_diagnostics", "extra": 1})).is_err()
    );
    serde_json::from_value::<CliQuery>(json!({"op": "bucket_status"})).expect("bucket_status");
    assert!(
        serde_json::from_value::<CliQuery>(json!({"op": "bucket_status", "extra": 1})).is_err()
    );
    serde_json::from_value::<CliQuery>(json!({"op": "cache_status"})).expect("cache_status");
    serde_json::from_value::<CliQuery>(json!({"op": "nexus_auth_status"}))
        .expect("nexus_auth_status");
    serde_json::from_value::<CliQuery>(json!({"op": "nexus_auth_clear"}))
        .expect("nexus_auth_clear");
    serde_json::from_value::<CliWrite>(json!({"op": "update_main_bucket"}))
        .expect("update_main_bucket");
    serde_json::from_value::<CliWrite>(json!({"op": "nexus_auth_login"}))
        .expect("nexus_auth_login");
    assert!(
        serde_json::from_value::<CliWrite>(json!({"op": "nexus_auth_login", "apiKey": "x"}))
            .is_err()
    );
    serde_json::from_value::<HostOp>(json!({"op": "prune_cache"})).expect("prune_cache");
    serde_json::from_value::<HostOp>(json!({"op": "update_settings"})).expect("update_settings");
    serde_json::from_value::<HostOp>(json!({
        "op": "set_update_settings",
        "channel": "nightly",
        "checkOnStartup": false
    }))
    .expect("set_update_settings");
    assert!(
        serde_json::from_value::<HostOp>(json!({
            "op": "set_update_settings",
            "channel": "nightly",
            "checkOnStartup": false,
            "extra": true
        }))
        .is_err()
    );
    serde_json::from_value::<HostOp>(json!({"op": "check_for_update"})).expect("check_for_update");
    assert!(
        serde_json::from_value::<HostOp>(json!({"op": "check_for_update", "extra": true})).is_err()
    );
    serde_json::from_value::<CliWrite>(json!({"op": "install_update", "version": "0.12.0"}))
        .expect("install_update");
    assert!(serde_json::from_value::<CliWrite>(json!({"op": "install_update"})).is_err());
}

#[test]
fn install_fomod_accepts_optional_approvals_and_refuses_unknown_fields() {
    let installation = json!({"gameId": "balatro", "path": "C:/game"});
    let selections = json!({"steps": {}});
    let omitted: CliWrite = serde_json::from_value(json!({
        "op": "install_fomod",
        "installation": installation,
        "archive": "C:/mod.zip",
        "selections": selections
    }))
    .expect("approvals may be omitted");
    match omitted {
        CliWrite::InstallFomod { approvals, .. } => {
            assert!(!approvals.allow_native_injector);
            assert!(approvals.allow_executables.is_empty());
        }
        _ => panic!("expected install_fomod"),
    }
    let provided: CliWrite = serde_json::from_value(json!({
        "op": "install_fomod",
        "installation": installation,
        "archive": "C:/mod.zip",
        "selections": selections,
        "approvals": {
            "allowNativeInjector": true,
            "allowExecutables": ["tools/helper.exe"]
        }
    }))
    .expect("approvals may be provided");
    match provided {
        CliWrite::InstallFomod { approvals, .. } => {
            assert!(approvals.allow_native_injector);
            assert_eq!(approvals.allow_executables, ["tools/helper.exe"]);
        }
        _ => panic!("expected install_fomod"),
    }
    for unknown in [
        json!({
            "op": "install_fomod",
            "installation": installation,
            "archive": "C:/mod.zip",
            "selections": selections,
            "extra": true
        }),
        json!({
            "op": "install_fomod",
            "installation": installation,
            "archive": "C:/mod.zip",
            "selections": selections,
            "approvals": {"allowNativeInjector": false, "extra": true}
        }),
    ] {
        assert!(serde_json::from_value::<CliWrite>(unknown).is_err());
    }
}

#[test]
fn progress_payload_uses_the_contract_shape() {
    let event = ProgressEvent::Commit {
        package: Some("main/example/mod".into()),
    };
    let payload = progress_payload("run-1", &event);
    assert_eq!(payload["runId"], "run-1");
    assert_eq!(payload["event"]["phase"], "commit");
    assert_eq!(payload["event"]["package"], "main/example/mod");
    assert!(payload["event"].get("bytes").is_none());
    assert!(payload["event"].get("outcome").is_none());
}

#[test]
fn a_write_result_carries_the_operation_id_it_committed() {
    let first = with_operation_id(json!({
        "installed": {"id": "txn-first"},
        "operation_id": "txn-first",
    }));
    let later = with_operation_id(json!({"operation_id": "txn-later"}));
    assert_eq!(first["operationId"], "txn-first");
    assert_eq!(later["operationId"], "txn-later");
    assert_eq!(first["operation_id"], "txn-first");
    assert_eq!(first["installed"]["id"], "txn-first");
}

#[test]
fn a_write_result_without_an_operation_id_does_not_guess_one() {
    let result = with_operation_id(json!({"installed": {"id": "txn-first"}}));
    assert!(result.get("operationId").is_none());
    assert_eq!(
        with_operation_id(json!(["not", "an", "object"])),
        json!(["not", "an", "object"])
    );
}

#[test]
fn a_cancel_that_arrives_during_the_checks_refuses_the_write() {
    let runs = Arc::new(Runs::default());
    let run = runs.start("run-1").expect("first start");
    ensure_not_cancelled(&run).expect("a fresh run may write");

    assert!(runs.cancel("run-1"));

    let error = ensure_not_cancelled(&run).expect_err("a cancelled run must not write");
    assert_eq!(error.code(), "CANCELLED");
}

#[test]
fn cli_write_registers_cancellation_before_dispatching_any_write() {
    let source = read("src/app/commands/dispatch.rs");
    let start = source
        .find("pub(crate) async fn cli_write(")
        .expect("cli_write exists");
    let body = &source[start..];
    let registered = body
        .find("state.runs.start(&run_id)?")
        .expect("cli_write must register its run once");
    let dispatched = body
        .find("match request")
        .expect("cli_write dispatches request");
    assert!(
        registered < dispatched,
        "cli_write must register cancellation before dispatching any write op"
    );
}
