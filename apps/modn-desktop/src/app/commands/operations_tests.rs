use super::{ensure_plan_unchanged, ensure_review_unchanged, executable_approval};
use crate::backend::PlanDocument;
use serde_json::{Value, json};

fn identity(seed: char) -> String {
    seed.to_string().repeat(64)
}

fn document(value: Value) -> PlanDocument {
    PlanDocument::decode(value).expect("a valid plan document")
}

fn with_blockers(blockers: Value) -> PlanDocument {
    document(json!({
        "archive_blake3": identity('a'),
        "status": "blocked",
        "metadata_only": true,
        "operations": [],
        "blockers": blockers,
        "review_identity": identity('1'),
    }))
}

fn blocked(message: &str) -> PlanDocument {
    with_blockers(json!([{"code": "EXECUTABLE_PAYLOAD", "message": message}]))
}

fn reviewed(digest: char, review: char) -> PlanDocument {
    document(json!({
        "archive_blake3": identity(digest),
        "status": "reviewable",
        "metadata_only": true,
        "operations": [{"source": "a.archive", "destination": "archive/pc/mod/a.archive"}],
        "blockers": [],
        "review_identity": identity(review),
    }))
}

#[test]
fn a_payload_blocker_names_the_exact_path_to_approve() {
    assert_eq!(
        executable_approval(&blocked("Executable payload: tools/helper.exe"), &[]),
        Some(vec!["tools/helper.exe".to_string()])
    );
    assert_eq!(
        executable_approval(&blocked("Executable target: mods/tools/run.exe"), &[]),
        Some(vec!["mods/tools/run.exe".to_string()])
    );
}

#[test]
fn a_derived_no_installable_files_blocker_keeps_the_executable_approval() {
    let plan = with_blockers(json!([
        {"code": "EXECUTABLE_PAYLOAD", "message": "Executable payload: tools/helper.exe"},
        {"code": "NO_INSTALLABLE_FILES", "message": "No files selected"},
    ]));
    assert_eq!(
        executable_approval(&plan, &[]),
        Some(vec!["tools/helper.exe".to_string()])
    );
    let derived_only = with_blockers(json!([
        {"code": "NO_INSTALLABLE_FILES", "message": "No files selected"}
    ]));
    assert_eq!(
        executable_approval(&derived_only, &[]),
        None,
        "a plan with no executable path offers nothing to approve"
    );
}

#[test]
fn permanent_and_unsafe_blockers_never_offer_an_approval() {
    let conflict = with_blockers(json!([
        {"code": "CONFLICT", "message": "Another package owns these files"}
    ]));
    assert_eq!(executable_approval(&conflict, &[]), None);

    let mixed = with_blockers(json!([
        {"code": "EXECUTABLE_PAYLOAD", "message": "Executable payload: tools/helper.exe"},
        {"code": "CONFLICT", "message": "Another package owns these files"},
    ]));
    assert_eq!(executable_approval(&mixed, &[]), None);

    for message in [
        "Executable payload: helper.exe",
        "Executable payload: tools/../helper.exe",
        "Executable payload: C:/tools/helper.exe",
        "Executable payload: /tools/helper.exe",
        "Executable payload: -tools/helper.exe",
        "Executable payload: ",
        "Executable payload: tools/helper.txt",
        "Something else",
    ] {
        assert_eq!(
            executable_approval(&blocked(message), &[]),
            None,
            "{message}"
        );
    }
}

#[test]
fn an_already_approved_path_does_not_ask_again() {
    assert_eq!(
        executable_approval(
            &blocked("Executable payload: tools/helper.exe"),
            &["tools/helper.exe".to_string()]
        ),
        None
    );
}

#[test]
fn a_plan_without_a_typed_pin_or_identity_is_refused_at_decode() {
    let valid = serde_json::to_value(reviewed('a', '1')).expect("encode");
    for (key, value) in [
        ("archive_blake3", Value::Null),
        ("archive_blake3", json!(7)),
        ("review_identity", Value::Null),
        ("review_identity", json!("nope")),
        ("review_identity", json!(identity('A'))),
        ("status", json!("unknown")),
    ] {
        let mut malformed = valid.clone();
        malformed[key] = value;
        assert!(PlanDocument::decode(malformed).is_err(), "{key}");
    }
    let mut missing = valid;
    missing
        .as_object_mut()
        .expect("object")
        .remove("review_identity");
    assert!(PlanDocument::decode(missing).is_err());
}

#[test]
fn the_review_recheck_refuses_a_changed_digest_or_identity() {
    let plan = reviewed('a', '1');
    ensure_review_unchanged(&plan, &reviewed('a', '1')).expect("the same review may write");
    assert_eq!(
        ensure_review_unchanged(&plan, &reviewed('b', '1'))
            .expect_err("a changed archive is refused")
            .code,
        "DIGEST_MISMATCH"
    );
    assert_eq!(
        ensure_review_unchanged(&plan, &reviewed('a', '2'))
            .expect_err("a changed plan is refused")
            .code,
        "PLAN_STALE"
    );
}

#[test]
fn the_approved_plan_recheck_compares_review_identities() {
    let plan = reviewed('a', '1');
    ensure_plan_unchanged(&plan, &plan.clone()).expect("an unchanged plan may write");
    assert_eq!(
        ensure_plan_unchanged(&plan, &reviewed('a', '2'))
            .expect_err("a changed approved plan is refused")
            .code,
        "PLAN_STALE"
    );
}
