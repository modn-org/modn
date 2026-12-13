use crate::config::{identifier, Config, Options};
use crate::progress::Reporter;
use crate::protocol::{Action, Session};
use crate::tools;
use clap::Parser;
use serde_json::{json, Value};
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, Ordering};
use tempfile::TempDir;
use tokio::io::{AsyncWriteExt, BufReader};

fn fixture() -> (TempDir, Config) {
    let temporary = tempfile::tempdir().expect("temporary fixture");
    let state = temporary.path().join("modn");
    std::fs::create_dir(&state).expect("state");
    let options = Options::parse_from([
        "modn-mcp".into(),
        "--backend".into(),
        std::env::current_exe()
            .expect("executable")
            .into_os_string(),
        "--state-dir".into(),
        state.into_os_string(),
        "--allow-root".into(),
        temporary.path().as_os_str().to_owned(),
    ]);
    let config = Config::new(options).expect("valid configuration");
    (temporary, config)
}

async fn reply(session: &mut Session, config: &Config, bytes: &[u8]) -> Value {
    match session.handle(config, bytes).await {
        Action::Reply(value) => value,
        _ => panic!("expected a reply"),
    }
}

#[test]
fn identifiers_refuse_switches_and_traversal() {
    for value in [
        "--yes",
        "../outside",
        "/absolute",
        "a\\b",
        "a\0b",
        "",
        "a b",
    ] {
        assert!(identifier(value).is_err(), "accepted {value:?}");
    }
    assert!(identifier("main/cyberpunk-2077/cet").is_ok());
}

#[test]
fn cancellation_notifications_name_their_target_request() {
    let cancel =
        br#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":"a"}}"#;
    assert_eq!(crate::protocol::cancelled_id(cancel), Some(json!("a")));
    assert_eq!(
        crate::protocol::cancelled_id(
            br#"{"jsonrpc":"2.0","id":"a","method":"notifications/cancelled","params":{"requestId":"a"}}"#
        ),
        None
    );
    assert_eq!(
        crate::protocol::cancelled_id(
            br#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{}}"#
        ),
        None
    );
    assert_eq!(
        crate::protocol::request_id(br#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#),
        Some(json!(7))
    );
    assert_eq!(
        crate::protocol::request_id(br#"{"jsonrpc":"2.0","method":"ping"}"#),
        None
    );
}

#[test]
fn queued_cancelled_requests_are_removed() {
    let mut pending = std::collections::VecDeque::from([
        crate::Input::Line(br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#.to_vec()),
        crate::Input::Line(br#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#.to_vec()),
    ]);
    assert!(crate::remove_pending(&mut pending, &json!(1)));
    assert_eq!(pending.len(), 1);
    assert!(!crate::remove_pending(&mut pending, &json!(1)));
    assert_eq!(pending.len(), 1);
}

#[test]
fn paths_require_scope_and_separate_state() {
    let (temporary, config) = fixture();
    let archive = temporary.path().join("a.zip");
    std::fs::write(&archive, b"fixture").expect("archive");
    assert!(config
        .input_path(archive.to_str().expect("UTF-8"), false)
        .is_ok());
    assert!(config.input_path("a.zip", false).is_err());
    assert!(config
        .input_path(config.state.to_str().expect("UTF-8"), true)
        .is_err());
    assert!(config
        .input_path(
            temporary
                .path()
                .parent()
                .expect("parent")
                .to_str()
                .expect("UTF-8"),
            true
        )
        .is_err());
}

#[test]
fn previews_and_writes_have_distinct_approval_contracts() {
    let (temporary, config) = fixture();
    let archive = temporary.path().join("a.zip");
    let game = temporary.path().join("game");
    std::fs::write(&archive, b"fixture").expect("archive");
    std::fs::create_dir(&game).expect("game");
    let input = json!({"archive":archive,"game_path":game,"game_id":"sample-game"});
    let args = tools::arguments(&config, "preview_install", input.clone()).expect("preview");
    assert!(args.contains(&"--dry-run".into()));
    assert!(!args.contains(&"--download".into()));
    assert!(tools::arguments(&config, "install_archive", input.clone()).is_err());
    let mut approved = input;
    approved["approved"] = json!(true);
    assert!(tools::arguments(&config, "install_archive", approved.clone()).is_err());
    assert!(tools::arguments(&config, "preview_install", approved).is_err());
}

#[test]
fn arbitrary_backend_options_are_not_arguments() {
    let (_temporary, config) = fixture();
    for input in [
        json!({"argv":["recover","--yes"]}),
        json!({"state_dir":"other"}),
        json!([]),
        json!(null),
        json!(true),
        json!(1),
        json!("arguments"),
    ] {
        assert!(tools::arguments(&config, "registered_games", input).is_err());
    }
    assert!(tools::arguments(&config, "catalog_search", json!({"query":"--yes"})).is_err());
    assert_eq!(
        tools::list(false)["tools"].as_array().expect("tools").len(),
        15
    );
    assert!(!tools::known("install_archive", false));
}

#[tokio::test]
async fn protocol_ids_lifecycle_and_errors() {
    let (_temporary, config) = fixture();
    let mut session = Session::default();
    for (input, code) in [
        (b"{".as_slice(), -32700),
        (b"[]".as_slice(), -32600),
        (
            br#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#.as_slice(),
            -32600,
        ),
    ] {
        let response = reply(&mut session, &config, input).await;
        assert_eq!(response["error"]["code"], code);
        assert_eq!(response["id"], Value::Null);
    }
    let ping = reply(
        &mut session,
        &config,
        br#"{"jsonrpc":"2.0","id":"same","method":"ping"}"#,
    )
    .await;
    assert_eq!(ping["id"], "same");
    assert_eq!(ping["result"], json!({}));
    assert!(matches!(
        session
            .handle(
                &config,
                br#"{"jsonrpc":"2.0","method":"tools/call","params":{"name":"install_archive"}}"#
            )
            .await,
        Action::Silent
    ));
    let early = reply(
        &mut session,
        &config,
        br#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
    )
    .await;
    assert_eq!(early["error"]["code"], -32600);
}

fn events(reporter: &mut Reporter, lines: &[&str]) -> Vec<Value> {
    lines
        .iter()
        .filter_map(|line| reporter.event(line))
        .collect()
}

#[test]
fn progress_notifications_follow_each_phase() {
    let mut reporter = Reporter::new(Some(json!("token")));
    let notifications = events(
        &mut reporter,
        &[
            r#"{"phase":"resolve"}"#,
            r#"{"phase":"download","package":"main/game/mod","bytes":0,"total":4096}"#,
            r#"{"phase":"download","package":"main/game/mod","bytes":4096,"total":4096}"#,
            r#"{"phase":"extract","package":"main/game/mod"}"#,
            r#"{"phase":"stage","package":"main/game/mod"}"#,
            r#"{"phase":"commit","package":"main/game/mod"}"#,
            r#"{"phase":"result","outcome":"succeeded"}"#,
        ],
    );
    assert_eq!(notifications.len(), 7);
    assert_eq!(notifications[0]["params"]["message"], json!("resolving"));
    assert_eq!(notifications[1]["params"]["total"], json!(4096));
    assert_eq!(
        notifications[1]["params"]["message"],
        json!("downloading main/game/mod")
    );
    assert_eq!(
        notifications[3]["params"]["message"],
        json!("extracting main/game/mod")
    );
    assert_eq!(
        notifications[5]["params"]["message"],
        json!("committing main/game/mod")
    );
    assert_eq!(notifications[6]["params"]["message"], json!("succeeded"));
    let mut last = 0;
    for notification in &notifications {
        assert_eq!(notification["params"]["progressToken"], json!("token"));
        let progress = notification["params"]["progress"]
            .as_u64()
            .expect("progress");
        assert!(progress > last, "progress must increase");
        last = progress;
    }
    assert!(reporter.is_committed());
    assert!(!reporter.is_cancelled());
}

#[test]
fn no_token_reports_nothing_but_tracks_the_commit_point() {
    let mut reporter = Reporter::new(None);
    assert!(events(
        &mut reporter,
        &[
            r#"{"phase":"resolve"}"#,
            r#"{"phase":"commit","package":null}"#,
            r#"{"phase":"result","outcome":"failed"}"#,
        ],
    )
    .is_empty());
    assert!(reporter.is_committed());
    assert!(!reporter.is_cancelled());
}

#[test]
fn cancellation_before_the_commit_point_stops_the_call() {
    let completion = crate::backend::Completion {
        result: Err(anyhow::anyhow!("backend failed with exit 1")),
        committed: false,
        cancelled: true,
    };
    assert!(matches!(tools::reply(completion), tools::Reply::Cancelled));
}

#[test]
fn cancellation_after_the_commit_point_completes_the_call() {
    let mut reporter = Reporter::new(None);
    reporter.event(r#"{"phase":"commit","package":"main/game/mod"}"#);
    assert!(reporter.is_committed());
    let completion = crate::backend::Completion {
        result: Ok(json!({"installed":true})),
        committed: true,
        cancelled: false,
    };
    match tools::reply(completion) {
        tools::Reply::Response(response) => assert_eq!(response["isError"], false),
        tools::Reply::Cancelled => panic!("a committed call must respond"),
    }
}

#[test]
fn malformed_progress_lines_are_ignored() {
    let mut reporter = Reporter::new(Some(json!(7)));
    assert!(reporter.event("not JSON").is_none());
    assert!(reporter.event(r#"{"phase":"unknown"}"#).is_none());
    assert!(!reporter.is_committed());
}

#[tokio::test]
async fn session_state_machine_enforces_uninitialized_initializing_ready() {
    let (_temporary, config) = fixture();
    let mut session = Session::default();
    assert_eq!(session, Session::Uninitialized);

    assert!(matches!(
        session
            .handle(
                &config,
                br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#
            )
            .await,
        Action::Silent
    ));
    assert_eq!(session, Session::Uninitialized);

    let bad_init = reply(
        &mut session,
        &config,
        br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
    )
    .await;
    assert_eq!(bad_init["error"]["code"], -32602);
    assert_eq!(session, Session::Uninitialized);

    let init = reply(
        &mut session,
        &config,
        br#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#,
    )
    .await;
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(session, Session::Initializing);

    let early_list = reply(
        &mut session,
        &config,
        br#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#,
    )
    .await;
    assert_eq!(early_list["error"]["code"], -32600);

    let dup_init = reply(
        &mut session,
        &config,
        br#"{"jsonrpc":"2.0","id":4,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#,
    )
    .await;
    assert_eq!(dup_init["error"]["code"], -32600);

    assert!(matches!(
        session
            .handle(
                &config,
                br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#
            )
            .await,
        Action::Silent
    ));
    assert_eq!(session, Session::Ready);

    let list = reply(
        &mut session,
        &config,
        br#"{"jsonrpc":"2.0","id":5,"method":"tools/list"}"#,
    )
    .await;
    assert!(list["result"]["tools"].is_array(), "{list}");

    let post_ready_init = reply(
        &mut session,
        &config,
        br#"{"jsonrpc":"2.0","id":6,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#,
    )
    .await;
    assert_eq!(post_ready_init["error"]["code"], -32600);
}

#[tokio::test]
async fn pending_queue_preserves_fifo_and_never_executes_overflow_notifications() {
    let (_temporary, config) = fixture();
    let mut session = Session::Initializing;
    let mut queue = crate::PendingQueue::default();
    let active = json!("active");

    for id in 1..=4 {
        let line = format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"ping"}}"#).into_bytes();
        assert!(matches!(
            queue.enqueue_during_call(&active, crate::Input::Line(line)),
            crate::EnqueueOutcome::Queued
        ));
    }

    assert!(matches!(
        queue.enqueue_during_call(
            &active,
            crate::Input::Line(br#"{"jsonrpc":"2.0","id":5,"method":"ping"}"#.to_vec())
        ),
        crate::EnqueueOutcome::Reply(reply) if reply["error"]["code"] == -32000 && reply["id"] == 5
    ));
    assert!(matches!(
        queue.enqueue_during_call(&active, crate::Input::Oversize),
        crate::EnqueueOutcome::Reply(reply) if reply["error"]["code"] == -32600 && reply["id"].is_null()
    ));
    assert!(matches!(
        queue.enqueue_during_call(&active, crate::Input::Line(b"{".to_vec())),
        crate::EnqueueOutcome::Reply(reply) if reply["error"]["code"] == -32700 && reply["id"].is_null()
    ));
    assert!(matches!(
        queue.enqueue_during_call(
            &active,
            crate::Input::Line(br#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#.to_vec())
        ),
        crate::EnqueueOutcome::Reply(reply) if reply["error"]["code"] == -32600 && reply["id"].is_null()
    ));
    assert!(matches!(
        queue.enqueue_during_call(
            &active,
            crate::Input::Line(
                br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#.to_vec()
            )
        ),
        crate::EnqueueOutcome::Dropped
    ));
    assert_eq!(
        session,
        Session::Initializing,
        "overflow notification must not mutate session state ahead of queued requests"
    );

    let early = reply(
        &mut session,
        &config,
        br#"{"jsonrpc":"2.0","id":6,"method":"tools/list"}"#,
    )
    .await;
    assert_eq!(early["error"]["code"], -32600);

    assert!(matches!(
        queue.enqueue_during_call(
            &active,
            crate::Input::Line(
                br#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":"active"}}"#
                    .to_vec()
            )
        ),
        crate::EnqueueOutcome::CancelActive
    ));
    assert!(matches!(
        queue.enqueue_during_call(
            &active,
            crate::Input::Line(
                br#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":2}}"#
                    .to_vec()
            )
        ),
        crate::EnqueueOutcome::CancelledQueued
    ));

    let mut drained = Vec::new();
    while let Some(input) = queue.pop_front() {
        if let Some(id) = input.request_id() {
            drained.push(id);
        }
    }
    assert_eq!(drained, vec![json!(1), json!(3), json!(4)]);
}

#[test]
fn run_phase_transitions_disarm_kill_once_committed() {
    let status = std::process::Command::new(if cfg!(windows) { "cmd" } else { "true" })
        .args(if cfg!(windows) {
            ["/C", "exit 0"].as_slice()
        } else {
            &[]
        })
        .status()
        .expect("exit status");

    let mut phase = crate::backend::RunPhase::new();
    assert!(phase.may_kill());
    assert!(!phase.is_committed());

    assert!(phase.request_user_cancel());
    assert!(phase.may_kill());
    assert!(!phase.is_committed());

    phase.mark_committed();
    assert!(!phase.may_kill());
    assert!(phase.is_committed());

    phase.mark_exited(status);
    assert!(!phase.may_kill());
    assert!(phase.is_committed());
    assert_eq!(phase.exit_status(), Some(status));

    let mut late = crate::backend::RunPhase::new();
    late.mark_exited(status);
    assert!(!late.is_committed());
    late.mark_committed();
    assert!(late.is_committed());
}

#[tokio::test]
async fn backend_run_preserves_committed_true_on_post_commit_stdout_overflow() {
    let temporary = tempfile::tempdir().expect("fixture");
    let source =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/backend.rs");
    let binary = temporary.path().join(if cfg!(windows) {
        "fault-backend.exe"
    } else {
        "fault-backend"
    });
    let compiled = std::process::Command::new("rustc")
        .arg(&source)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("rustc runs");
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );

    let state = temporary.path().join("modn");
    std::fs::create_dir(&state).expect("state");
    std::fs::write(state.join("mode"), "commit_overflow").expect("mode");
    let options = Options::parse_from([
        "modn-mcp".into(),
        "--backend".into(),
        binary.into_os_string(),
        "--state-dir".into(),
        state.clone().into_os_string(),
        "--allow-root".into(),
        temporary.path().as_os_str().to_owned(),
        "--timeout-seconds".into(),
        "5".into(),
    ]);
    let config = Config::new(options).expect("config");

    let (notifications, mut progress) =
        tokio::sync::mpsc::channel(crate::backend::PROGRESS_CHANNEL_CAPACITY);
    let (_cancellation, signals) = tokio::sync::mpsc::channel(1);
    let completion = crate::backend::run(
        &config,
        &["game".into(), "list".into()],
        Some(json!("overflow-unit")),
        crate::backend::Channels {
            notifications,
            cancellation: signals,
        },
    )
    .await;

    assert!(completion.committed, "committed flag must be preserved");
    assert!(!completion.cancelled);
    let error = completion.result.expect_err("overflow must fail");
    assert!(
        error.to_string().contains("OUTPUT_AFTER_COMMIT"),
        "{error:#}"
    );
    assert!(
        state.join("finished").exists(),
        "committed child must not be killed"
    );
    let mut events = Vec::new();
    while let Ok(notification) = progress.try_recv() {
        events.push(notification);
    }
    assert!(
        events
            .iter()
            .any(|item| item["params"]["message"] == json!("committing fixture")),
        "{events:?}"
    );
}

#[tokio::test]
async fn drain_ready_stderr_observes_buffered_commit_before_kill() {
    let mut payload = String::new();
    for _ in 0..150 {
        payload.push_str("{\"phase\":\"resolve\"}\n");
    }
    payload.push_str("{\"phase\":\"commit\",\"package\":\"fixture\"}\n");

    let (notifications, mut rx) =
        tokio::sync::mpsc::channel(crate::backend::PROGRESS_CHANNEL_CAPACITY);
    let mut phase = crate::backend::RunPhase::new();
    let kill_flag = AtomicBool::new(true);

    let committed = crate::backend::drain_stderr_for_test(
        BufReader::new(Cursor::new(payload.into_bytes())),
        Some(json!("drain-commit")),
        notifications,
        &mut phase,
        &kill_flag,
    )
    .await;

    assert!(committed);
    assert!(!phase.may_kill());
    assert!(phase.is_committed());
    assert!(!kill_flag.load(Ordering::SeqCst));
    let mut forwarded = Vec::new();
    while let Ok(item) = rx.try_recv() {
        forwarded.push(item);
    }
    assert!(
        forwarded
            .iter()
            .any(|item| item["params"]["message"] == json!("committing fixture")),
        "{forwarded:?}"
    );
}

#[tokio::test]
async fn drain_ready_stderr_stops_at_max_lines_without_starving_kill() {
    let mut payload = String::new();
    for _ in 0..(crate::backend::STDERR_DRAIN_MAX_LINES + 64) {
        payload.push_str("{\"phase\":\"resolve\"}\n");
    }

    let (notifications, _rx) =
        tokio::sync::mpsc::channel(crate::backend::PROGRESS_CHANNEL_CAPACITY);
    let mut phase = crate::backend::RunPhase::new();
    let kill_flag = AtomicBool::new(true);

    let committed = crate::backend::drain_stderr_for_test(
        BufReader::new(Cursor::new(payload.into_bytes())),
        Some(json!("drain-bound")),
        notifications,
        &mut phase,
        &kill_flag,
    )
    .await;

    assert!(!committed);
    assert!(phase.may_kill());
    assert!(!phase.is_committed());
    assert!(kill_flag.load(Ordering::SeqCst));
}

#[tokio::test]
async fn drain_ready_stderr_stops_on_idle_pipe_without_commit() {
    let (_writer, reader) = tokio::io::duplex(64);
    let (notifications, _rx) =
        tokio::sync::mpsc::channel(crate::backend::PROGRESS_CHANNEL_CAPACITY);
    let mut phase = crate::backend::RunPhase::new();
    let kill_flag = AtomicBool::new(true);
    let started = std::time::Instant::now();

    let committed = crate::backend::drain_stderr_for_test(
        BufReader::new(reader),
        Some(json!("drain-idle")),
        notifications,
        &mut phase,
        &kill_flag,
    )
    .await;

    assert!(started.elapsed() < std::time::Duration::from_secs(1));
    assert!(!committed);
    assert!(phase.may_kill());
    assert!(kill_flag.load(Ordering::SeqCst));
}

#[tokio::test]
async fn drain_ready_stderr_reaches_commit_after_oversized_line() {
    let mut payload = vec![b'x'; crate::backend::OUTPUT_LIMIT + 4096];
    payload.extend_from_slice(b"\n{\"phase\":\"commit\",\"package\":\"fixture\"}\n");

    let (notifications, mut rx) =
        tokio::sync::mpsc::channel(crate::backend::PROGRESS_CHANNEL_CAPACITY);
    let mut phase = crate::backend::RunPhase::new();
    let kill_flag = AtomicBool::new(true);

    let committed = crate::backend::drain_stderr_for_test(
        BufReader::new(Cursor::new(payload)),
        Some(json!("drain-oversized")),
        notifications,
        &mut phase,
        &kill_flag,
    )
    .await;

    assert!(committed);
    assert!(!phase.may_kill());
    assert!(phase.is_committed());
    assert!(!kill_flag.load(Ordering::SeqCst));
    let mut forwarded = Vec::new();
    while let Ok(item) = rx.try_recv() {
        forwarded.push(item);
    }
    assert!(
        forwarded
            .iter()
            .any(|item| item["params"]["message"] == json!("committing fixture")),
        "{forwarded:?}"
    );
}

#[tokio::test]
async fn line_reader_reports_oversized_before_newline() {
    let (mut writer, reader) = tokio::io::duplex(crate::backend::OUTPUT_LIMIT + 16 * 1024);
    let payload = vec![b'x'; crate::backend::OUTPUT_LIMIT + 1024];
    writer
        .write_all(&payload)
        .await
        .expect("write unterminated");

    let result = tokio::time::timeout(
        std::time::Duration::from_secs(1),
        crate::backend::next_stderr_line_is_oversized(BufReader::new(reader)),
    )
    .await
    .expect("oversized line must report promptly before newline")
    .expect("line reader succeeds");

    assert!(result);
}
