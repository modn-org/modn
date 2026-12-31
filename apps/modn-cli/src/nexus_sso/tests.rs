use super::*;
use modn_core::error::code_of;
use serde_json::{json, Value};
use std::net::TcpListener;
use std::thread::{self, JoinHandle};

const KEY: &str = "SSO_SECRET_KEY_123";

type Connection = Box<dyn FnOnce(Value, &mut WebSocket<TcpStream>) + Send>;

fn service(connections: Vec<Connection>) -> (String, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("listener");
    let url = format!("ws://{}", listener.local_addr().expect("address"));
    let handle = thread::spawn(move || {
        for serve in connections {
            let (stream, _) = listener.accept().expect("client");
            let mut socket = tungstenite::accept(stream).expect("handshake");
            let request = match socket.read().expect("request") {
                Message::Text(text) => serde_json::from_str(text.as_str()).expect("request JSON"),
                other => panic!("unexpected request {other:?}"),
            };
            serve(request, &mut socket);
        }
    });
    (url, handle)
}

fn send(socket: &mut WebSocket<TcpStream>, value: Value) {
    socket
        .send(Message::text(value.to_string()))
        .expect("reply");
}

fn sign_in(endpoint: &str, timeout: Duration) -> (Result<NexusApiKey>, Vec<String>) {
    let mut opened = Vec::new();
    let result = SignIn {
        endpoint,
        application: "modn",
        heartbeat: HEARTBEAT,
        timeout,
    }
    .run(&mut |url: &str| opened.push(url.to_owned()));
    (result, opened)
}

fn token(value: &str) -> Value {
    json!({"success": true, "data": {"connection_token": value}, "error": null})
}

#[test]
fn sign_in_returns_the_api_key_and_opens_the_approval_page_once() {
    let (url, service) = service(vec![Box::new(|request, socket| {
        assert_eq!(request["protocol"], 2, "{request}");
        assert_eq!(request["token"], Value::Null, "{request}");
        send(socket, token("connection-1"));
        send(
            socket,
            json!({"success": true, "data": {"api_key": KEY}, "error": null}),
        );
        socket.read().ok();
    })]);
    let (result, opened) = sign_in(&url, Duration::from_secs(10));
    assert_eq!(result.expect("key").expose_secret(), KEY);
    service.join().expect("service");
    assert_eq!(opened.len(), 1, "{opened:?}");
    assert!(
        opened[0].starts_with("https://www.nexusmods.com/sso?id=")
            && opened[0].ends_with("&application=modn"),
        "{opened:?}"
    );
}

#[test]
fn sign_in_reconnects_with_the_same_id_and_connection_token() {
    let (url, service) = service(vec![
        Box::new(|request, socket| {
            assert!(request["id"].as_str().is_some_and(|id| !id.is_empty()));
            send(socket, token("connection-1"));
            socket.close(None).ok();
            socket.flush().ok();
        }),
        Box::new(|request, socket| {
            assert_eq!(request["token"], "connection-1", "{request}");
            send(socket, json!({"success": true, "data": {"api_key": KEY}}));
            socket.read().ok();
        }),
    ]);
    let (result, opened) = sign_in(&url, Duration::from_secs(10));
    assert_eq!(result.expect("key").expose_secret(), KEY);
    service.join().expect("service");
    assert_eq!(opened.len(), 1, "the page opens once: {opened:?}");
}

#[test]
fn a_refusal_reports_nexus_sso_rejected_with_the_reason() {
    let (url, service) = service(vec![Box::new(|_, socket| {
        send(
            socket,
            json!({"success": false, "data": null, "error": "Application not found"}),
        );
        socket.read().ok();
    })]);
    let error = sign_in(&url, Duration::from_secs(10))
        .0
        .expect_err("refused");
    service.join().expect("service");
    assert_eq!(code_of(&error), Some(ErrorCode::NexusSsoRejected));
    assert!(
        error.to_string().contains("Application not found"),
        "{error}"
    );
}

#[test]
fn an_unapproved_request_reports_nexus_sso_timeout() {
    let (url, service) = service(vec![Box::new(|_, socket| {
        send(socket, token("connection-1"));
        socket.read().ok();
    })]);
    let error = sign_in(&url, Duration::from_secs(1))
        .0
        .expect_err("timeout");
    assert_eq!(code_of(&error), Some(ErrorCode::NexusSsoTimeout));
    service.join().expect("service");
}

#[test]
fn a_sign_in_that_waits_for_approval_keeps_reporting() {
    use modn_core::progress::{CancellationToken, OperationControl, ProgressEvent};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    let (url, service) = service(vec![Box::new(|_, socket| {
        send(socket, token("connection-1"));
        thread::sleep(Duration::from_millis(1500));
        send(
            socket,
            json!({"success": true, "data": {"api_key": KEY}, "error": null}),
        );
        socket.read().ok();
    })]);
    let reports = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&reports);
    let control = OperationControl::new(CancellationToken::new(), move |event| {
        assert_eq!(event, &ProgressEvent::Resolve);
        counter.fetch_add(1, Ordering::SeqCst);
    });
    SignIn {
        endpoint: &url,
        application: "modn",
        heartbeat: Duration::from_millis(300),
        timeout: Duration::from_secs(10),
    }
    .run_with_control(&mut |_| {}, &control)
    .expect("key");
    service.join().expect("service");
    assert!(reports.load(Ordering::SeqCst) >= 3, "{reports:?}");
}

#[test]
fn an_unreachable_service_reports_nexus_sso_unavailable() {
    let port = TcpListener::bind("127.0.0.1:0")
        .expect("free port")
        .local_addr()
        .expect("address")
        .port();
    let error = sign_in(&format!("ws://127.0.0.1:{port}"), Duration::from_secs(1))
        .0
        .expect_err("unreachable");
    assert_eq!(code_of(&error), Some(ErrorCode::NexusSsoUnavailable));
}

#[test]
fn an_invalid_key_is_refused_without_echoing_it() {
    let secret = "BAD\u{7}KEY_SECRET";
    let (url, service) = service(vec![Box::new(move |_, socket| {
        send(
            socket,
            json!({"success": true, "data": {"api_key": secret}}),
        );
        socket.read().ok();
    })]);
    let error = sign_in(&url, Duration::from_secs(10))
        .0
        .expect_err("invalid");
    service.join().expect("service");
    assert_eq!(code_of(&error), Some(ErrorCode::NexusSsoRejected));
    assert!(!format!("{error:#}").contains("KEY_SECRET"), "{error:#}");
}

#[test]
fn an_invalid_application_slug_is_refused_before_any_connection() {
    let error = SignIn {
        endpoint: "ws://127.0.0.1:9",
        application: "Bad Slug",
        heartbeat: HEARTBEAT,
        timeout: Duration::from_secs(1),
    }
    .run(&mut |_| panic!("no page"))
    .expect_err("invalid slug");
    assert_eq!(code_of(&error), Some(ErrorCode::InvalidArguments));
}
