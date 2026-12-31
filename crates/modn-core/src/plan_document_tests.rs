use super::{PlanDocument, ReviewIdentity};
use crate::error::{code_of, ErrorCode};
use crate::planning::{InstallPlan, PlanIssue, PlanStatus, PlannedFile};
use std::path::PathBuf;

fn plan() -> InstallPlan {
    InstallPlan {
        archive_blake3: "ab".repeat(32),
        game_installation: PathBuf::from("C:/Games/Example"),
        status: PlanStatus::Reviewable,
        metadata_only: true,
        operations: vec![PlannedFile {
            source: "Data/a.esp".to_owned(),
            destination: "Data/a.esp".to_owned(),
            bytes: 3,
            kind: "file".to_owned(),
            owned_directory: None,
            root: "game".to_owned(),
        }],
        blockers: Vec::new(),
        skipped_generated_files: Vec::new(),
        kept_settings: Vec::new(),
        settings_folders: Vec::new(),
        content_base: None,
        content_root: None,
        overrides: Vec::new(),
    }
}

#[test]
fn the_document_flattens_the_plan_and_adds_the_identity() {
    let document = PlanDocument::new(plan()).expect("document");
    let json: serde_json::Value = serde_json::to_value(&document).expect("encode");
    let mut keys: Vec<&str> = json
        .as_object()
        .expect("object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "archive_blake3",
            "blockers",
            "game_installation",
            "metadata_only",
            "operations",
            "overrides",
            "review_identity",
            "skipped_generated_files",
            "status",
        ]
    );
    assert_eq!(json["status"], "reviewable");
    assert_eq!(json["review_identity"], document.review_identity().as_str());
}

#[test]
fn the_identity_is_pinned_for_a_fixed_plan() {
    let identity = ReviewIdentity::of(&plan()).expect("identity");
    assert_eq!(
        identity.as_str(),
        "baa504fc9d7dec9a11effb49bf95b00d972b6d8e9e389efeb715add7247d1601"
    );
    assert_eq!(identity, ReviewIdentity::of(&plan()).expect("again"));
    let mut changed = plan();
    changed.operations[0].bytes = 4;
    assert_ne!(identity, ReviewIdentity::of(&changed).expect("changed"));
}

#[test]
fn a_document_round_trips_through_json() {
    let document = PlanDocument::new(plan()).expect("document");
    let json = serde_json::to_string(&document).expect("encode");
    assert_eq!(PlanDocument::decode(&json).expect("decode"), document);
}

#[test]
fn a_tampered_document_is_stale() {
    let document = PlanDocument::new(plan()).expect("document");
    let mut json = serde_json::to_value(&document).expect("encode");
    json["operations"][0]["destination"] = "Data/b.esp".into();
    let error = PlanDocument::decode(&json.to_string()).expect_err("stale");
    assert_eq!(code_of(&error), Some(ErrorCode::PlanStale));
}

#[test]
fn an_identity_must_be_lowercase_hex() {
    assert!("AB".repeat(32).parse::<ReviewIdentity>().is_err());
    assert!("ab".parse::<ReviewIdentity>().is_err());
    assert!("ab".repeat(32).parse::<ReviewIdentity>().is_ok());
}

#[test]
fn only_an_unblocked_metadata_plan_with_operations_is_reviewable() {
    assert!(PlanDocument::new(plan()).expect("document").reviewable());
    let mut blocked = plan();
    blocked.status = PlanStatus::Blocked;
    blocked.blockers.push(PlanIssue {
        code: "x".to_owned(),
        message: "x".to_owned(),
        executable: None,
    });
    assert!(!PlanDocument::new(blocked).expect("document").reviewable());
    let mut empty = plan();
    empty.operations.clear();
    assert!(!PlanDocument::new(empty.clone())
        .expect("document")
        .reviewable());
    empty.kept_settings = vec!["config/a.cfg".to_owned()];
    assert!(PlanDocument::new(empty).expect("document").reviewable());
}
