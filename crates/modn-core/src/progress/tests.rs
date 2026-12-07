use super::*;
use std::sync::Mutex;

fn recording(token: CancellationToken) -> (OperationControl, Arc<Mutex<Vec<ProgressEvent>>>) {
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&events);
    let control = OperationControl::new(token, move |event| {
        sink.lock().expect("event log lock").push(event.clone());
    });
    (control, events)
}

fn extract() -> ProgressEvent {
    ProgressEvent::Extract {
        package: Some("main/game/mod".to_owned()),
    }
}

#[test]
fn events_serialize_as_one_object_with_a_phase() {
    let cases = [
        (ProgressEvent::Resolve, r#"{"phase":"resolve"}"#),
        (
            ProgressEvent::Download {
                package: Some("main/game/mod".to_owned()),
                bytes: 10,
                total: None,
            },
            r#"{"phase":"download","package":"main/game/mod","bytes":10,"total":null}"#,
        ),
        (
            ProgressEvent::Stage { package: None },
            r#"{"phase":"stage"}"#,
        ),
        (
            ProgressEvent::Result {
                outcome: Outcome::Cancelled,
                error: Some(ErrorCode::Cancelled),
            },
            r#"{"phase":"result","outcome":"cancelled","error":"CANCELLED"}"#,
        ),
        (
            ProgressEvent::Result {
                outcome: Outcome::Succeeded,
                error: None,
            },
            r#"{"phase":"result","outcome":"succeeded"}"#,
        ),
    ];
    for (event, expected) in cases {
        assert_eq!(serde_json::to_string(&event).expect("event JSON"), expected);
    }
}

#[test]
fn cancellation_stops_before_the_commit_point_without_reporting() {
    let token = CancellationToken::new();
    let (control, events) = recording(token.clone());
    control
        .advance(ProgressEvent::Resolve)
        .expect("not cancelled");
    token.cancel();
    assert_eq!(control.advance(extract()), Err(Cancelled));
    assert_eq!(
        control.advance(ProgressEvent::Commit { package: None }),
        Err(Cancelled)
    );
    assert!(!control.is_committed());
    assert_eq!(*events.lock().expect("events"), [ProgressEvent::Resolve]);
}

#[test]
fn cancellation_after_the_commit_point_is_ignored() {
    let token = CancellationToken::new();
    let (control, events) = recording(token.clone());
    control
        .advance(ProgressEvent::Commit { package: None })
        .expect("not cancelled");
    token.cancel();
    assert!(!token.is_cancelled());
    assert_eq!(control.checkpoint(), Ok(()));
    control
        .advance(extract())
        .expect("committed operations ignore post-commit events");
    assert!(control.is_committed());
    assert_eq!(events.lock().expect("events").len(), 1);
}

#[test]
fn result_events_are_reported_even_when_cancelled() {
    let token = CancellationToken::new();
    let (control, events) = recording(token.clone());
    token.cancel();
    let result = ProgressEvent::Result {
        outcome: Outcome::Cancelled,
        error: Some(ErrorCode::Cancelled),
    };
    control
        .advance(result.clone())
        .expect("results are not checked");
    assert!(token.is_cancelled());
    assert!(!control.is_committed());
    control.finish_cancelled();
    assert_eq!(*events.lock().expect("events"), [result]);
}

#[test]
fn clones_share_the_token_and_the_commit_point() {
    let control = OperationControl::default();
    let clone = control.clone();
    clone
        .advance(ProgressEvent::Commit { package: None })
        .expect("not cancelled");
    control.token().cancel();
    assert!(!clone.token().is_cancelled());
    assert!(clone.is_committed());
    assert_eq!(control.checkpoint(), Ok(()));
}

#[test]
fn cas_cancel_vs_commit_race_is_mutually_exclusive() {
    for _ in 0..250 {
        let token = CancellationToken::new();
        let (control, events) = recording(token.clone());
        let barrier = Arc::new(std::sync::Barrier::new(2));
        let cancel_barrier = Arc::clone(&barrier);
        let cancel_token = token.clone();
        let cancel_handle = std::thread::spawn(move || {
            cancel_barrier.wait();
            cancel_token.cancel();
        });
        barrier.wait();
        let commit_result = control.advance(ProgressEvent::Commit { package: None });
        cancel_handle.join().expect("cancel thread");

        let log = events.lock().expect("events");
        match commit_result {
            Ok(()) => {
                assert!(control.is_committed());
                assert!(!token.is_cancelled());
                assert_eq!(log.len(), 1);
                assert!(matches!(log[0], ProgressEvent::Commit { .. }));
            }
            Err(Cancelled) => {
                assert!(!control.is_committed());
                assert!(token.is_cancelled());
                assert!(log.is_empty());
            }
        }
    }
}

#[test]
fn critical_section_counter_nests_and_public_guard_marks_active() {
    let counter = CriticalSectionCounter::new();
    assert!(!counter.is_active());
    let first = counter.enter();
    assert!(counter.is_active());
    {
        let second = counter.enter();
        assert!(counter.is_active());
        drop(second);
        assert!(counter.is_active());
    }
    drop(first);
    assert!(!counter.is_active());

    let global = enter_critical_section();
    assert!(in_critical_section());
    drop(global);
}

#[test]
fn events_after_result_are_suppressed() {
    let token = CancellationToken::new();
    let (control, events) = recording(token);
    control
        .advance(ProgressEvent::Commit { package: None })
        .expect("commit");
    control.finish(Outcome::Succeeded, None);
    control.advance(extract()).expect("post-result no-op");
    control
        .advance(ProgressEvent::Commit { package: None })
        .expect("post-result no-op");
    control.finish(Outcome::Failed, Some(ErrorCode::InstallFailed));
    let log = events.lock().expect("events");
    assert_eq!(log.len(), 2, "{log:?}");
    assert!(matches!(log[0], ProgressEvent::Commit { .. }));
    assert!(matches!(
        log[1],
        ProgressEvent::Result {
            outcome: Outcome::Succeeded,
            error: None
        }
    ));
    assert!(control.is_committed());
}

#[test]
fn non_result_events_after_commit_do_not_emit() {
    let token = CancellationToken::new();
    let (control, events) = recording(token);
    control
        .advance(ProgressEvent::Commit { package: None })
        .expect("commit");
    control.advance(extract()).expect("post-commit no-op");
    control
        .advance(ProgressEvent::Stage { package: None })
        .expect("post-commit no-op");
    let log = events.lock().expect("events");
    assert_eq!(log.len(), 1, "{log:?}");
    assert!(matches!(log[0], ProgressEvent::Commit { .. }));
}
