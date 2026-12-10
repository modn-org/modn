use super::support::Fixture;
use super::support::backend::{BackendErrorKind, CancelToken};
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

fn wait_for_file(path: &Path) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !path.is_file() {
        assert!(Instant::now() < deadline, "{path:?} never appeared");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn game_launch_returns_before_the_started_game_exits() {
    let f = Fixture::new();
    let args = f.registration_args("game-launch");
    let backend = f
        .backend
        .clone()
        .with_inactivity_timeout(Duration::from_secs(5));
    let result = backend
        .call_with_inactivity_timeout(&args)
        .expect("launch result");
    assert_eq!(result["game_id"], "fixture");
    let state = &f.backend.state;
    wait_for_file(&state.join("game-started"));
    assert!(
        !state.join("game-exited").exists(),
        "the desktop must not wait for the started game to exit"
    );
    fs::write(state.join("game-release"), b"yes").expect("release the fixture game");
    wait_for_file(&state.join("game-exited"));
}

#[test]
fn non_envelope_refusal_logs_stderr_details_without_exposing_them_in_display() {
    let f = Fixture::new();
    f.mode("failure");
    let error = f
        .backend
        .games()
        .expect_err("non-envelope refusal must fail");
    assert!(!error.to_string().contains("fixture refusal"));
    let log = fs::read_to_string(f.backend.state.join("log.txt")).expect("log.txt");
    let entry: serde_json::Value = serde_json::from_str(log.trim()).expect("one JSON line");
    assert_eq!(entry["source"], "desktop");
    assert_eq!(entry["code"], "BACKEND_FAILED");
    let details = entry["details"].as_str().expect("string details");
    assert!(details.starts_with("Backend refused"), "{details}");
    assert!(details.contains("fixture refusal"), "{details}");
}

#[test]
fn inactivity_refusal_preserves_uncovered_approvals() {
    let f = Fixture::new();
    let args = f.registration_args("approval-both");
    let error = f
        .backend
        .call_with_inactivity_timeout(&args)
        .expect_err("the approval refusal must fail");
    assert_eq!(error.kind(), BackendErrorKind::Refused);
    assert_eq!(error.code(), Some("NATIVE_INJECTOR_NOT_ALLOWED"));
    let approval = error
        .approval()
        .expect("inactivity calls must preserve uncovered approval details");
    assert!(approval.native_injector);
    assert_eq!(
        approval.executables,
        ["tools/native-helper.exe", "engine/tools/inject.exe"]
    );
    assert!(approval.complete);
}

#[test]
fn evidence_write_failure_does_not_hide_a_committed_result() {
    let f = Fixture::new();
    let blocked = f.backend.state.join("blocked-evidence");
    fs::write(&blocked, b"not a directory").expect("create blocking file");
    let mut backend = f.backend.clone();
    backend.evidence = Some(blocked);

    assert!(
        backend
            .call(&[OsString::from("game"), OsString::from("list")])
            .is_err(),
        "an uncommitted call fails closed when evidence cannot be written"
    );

    let args = f.progress_args("complete");
    let result = backend
        .call_with_progress(&args, &CancelToken::new(), &mut |_| {})
        .expect("committed operation must return its result despite evidence failure");
    assert_eq!(result["operation_id"], "fixture-operation");
}

fn release_pipe_holder(f: &Fixture) {
    let state = &f.backend.state;
    wait_for_file(&state.join("holder-started"));
    fs::write(state.join("holder-release"), b"yes").expect("release the pipe holder");
    wait_for_file(&state.join("holder-exited"));
}

#[test]
fn a_descendant_holding_the_pipes_does_not_block_a_progress_call() {
    let f = Fixture::new();
    let args = f.progress_args("descendant-holds-pipes");
    let start = Instant::now();
    let result = f
        .backend
        .call_with_progress(&args, &CancelToken::new(), &mut |_| {})
        .expect("a committed result must survive an inherited pipe handle");
    assert_eq!(result["id"], "owned-package");
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "EOF_GRACE must bound the wait for inherited pipe handles"
    );
    assert!(
        !f.backend.state.join("holder-exited").is_file(),
        "the descendant must still hold the pipes when the call returns"
    );
    release_pipe_holder(&f);
}

#[test]
fn a_descendant_holding_the_pipes_does_not_block_a_fixed_deadline_call() {
    let f = Fixture::new();
    f.mode("pipe-holder");
    let start = Instant::now();
    let games = f
        .backend
        .games()
        .expect("game list must survive an inherited pipe handle");
    assert_eq!(games, vec![f.game.clone()]);
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "EOF_GRACE must bound the wait for inherited pipe handles"
    );
    assert!(
        !f.backend.state.join("holder-exited").is_file(),
        "the descendant must still hold the pipes when the call returns"
    );
    release_pipe_holder(&f);
}

#[test]
fn a_timeout_cancel_that_exits_zero_before_the_kill_deadline_is_not_a_timeout() {
    let f = Fixture::new();
    let args = f.progress_args("exit-after-timeout-cancel");
    let backend = f
        .backend
        .clone()
        .with_inactivity_timeout(Duration::from_millis(200));
    let start = Instant::now();
    let result = backend
        .call_with_progress(&args, &CancelToken::new(), &mut |_| {})
        .expect("an un-killed exit 0 must win over the timeout cancel");
    assert_eq!(result["id"], "owned-package");
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "the exit must land before the cancel grace period expires"
    );
    assert!(
        !f.backend.state.join("write.json").is_file(),
        "the fixture exits before the commit point"
    );
}
