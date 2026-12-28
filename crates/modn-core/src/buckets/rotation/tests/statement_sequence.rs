use super::super::{
    apply_key_statements, key_statement_bytes, revocation_statement,
    rotation_statement_with_sequence, validate_historical_statements, KeyChangeKind, PinnedKeys,
    REVOCATION_FILE, REVOCATION_SIGNATURE_FILE, ROTATION_FILE, ROTATION_SIGNATURE_FILE,
};
use super::{catalog, pinned, rotation_body, sign, test_key, write};
use std::path::Path;

const CATALOG_NAME: &str = "community";

fn rotation(root: &Path, from: &str, to: &str, sequence: u64, signer: &super::TestKey) -> Vec<u8> {
    let body = rotation_statement_with_sequence(from, to, sequence).expect("rotation body");
    publish(root, KeyChangeKind::Rotated, &body, signer);
    body
}

fn publish(root: &Path, kind: KeyChangeKind, body: &[u8], signer: &super::TestKey) {
    let (body_file, signature_file) = match kind {
        KeyChangeKind::Rotated => (ROTATION_FILE, ROTATION_SIGNATURE_FILE),
        KeyChangeKind::Revoked => (REVOCATION_FILE, REVOCATION_SIGNATURE_FILE),
    };
    write(root, body_file, body);
    let signature = sign(signer, &key_statement_bytes(kind, CATALOG_NAME, body));
    write(root, signature_file, signature.as_bytes());
}

#[test]
fn an_unnumbered_statement_applies_only_in_an_unnumbered_revision() {
    let signer = test_key();
    let revocation = test_key();
    let successor = test_key();
    let from = signer.public.key_id().to_string();
    let cases = [
        (
            KeyChangeKind::Rotated,
            rotation_body(&from, &successor.text),
            &signer,
        ),
        (
            KeyChangeKind::Revoked,
            revocation_statement(&from, &successor.text).expect("revocation body"),
            &revocation,
        ),
    ];
    for (kind, body, author) in cases {
        let directory = catalog();
        publish(directory.path(), kind, &body, author);
        let apply = |sequence| {
            apply_key_statements(
                directory.path(),
                CATALOG_NAME,
                &pinned(&signer, Some(&revocation)),
                Some(&successor.public),
                sequence,
            )
        };
        let error = apply(Some(3)).expect_err("an unnumbered statement in a numbered revision");
        assert_eq!(
            crate::error::code_of(&error),
            Some(crate::error::ErrorCode::CatalogRollback)
        );
        assert!(error.to_string().contains("names no sequence"), "{error}");
        let outcome = apply(None).expect("an unnumbered revision accepts the statement");
        assert!(outcome.change.is_some());
    }
}

#[test]
fn an_unnumbered_statement_stays_history_in_a_numbered_revision() {
    let directory = catalog();
    let old = test_key();
    let current = test_key();
    let body = rotation_body(&old.public.key_id().to_string(), &current.text);
    publish(directory.path(), KeyChangeKind::Rotated, &body, &old);
    let outcome = apply_key_statements(
        directory.path(),
        CATALOG_NAME,
        &pinned(&current, None),
        Some(&current.public),
        Some(3),
    )
    .expect("a statement that moved an earlier pin is history");
    assert!(outcome.change.is_none());
    let ignored = validate_historical_statements(directory.path(), CATALOG_NAME, Some(3))
        .expect("a first sync accepts history");
    assert_eq!(ignored, vec!["rotation".to_owned()]);
}

#[test]
fn a_statement_that_applies_from_an_older_revision_is_a_rollback() {
    let directory = catalog();
    let signer = test_key();
    let successor = test_key();
    rotation(
        directory.path(),
        &signer.public.key_id().to_string(),
        &successor.text,
        2,
        &signer,
    );
    let error = apply_key_statements(
        directory.path(),
        CATALOG_NAME,
        &pinned(&signer, None),
        Some(&successor.public),
        Some(3),
    )
    .expect_err("a statement from an older revision is a replay");
    assert_eq!(
        crate::error::code_of(&error),
        Some(crate::error::ErrorCode::CatalogRollback)
    );
    assert!(
        error.to_string().contains("older revision is a replay"),
        "{error}"
    );
}

#[test]
fn a_statement_that_applies_at_the_revision_sequence_is_accepted() {
    let directory = catalog();
    let signer = test_key();
    let successor = test_key();
    rotation(
        directory.path(),
        &signer.public.key_id().to_string(),
        &successor.text,
        2,
        &signer,
    );
    let outcome = apply_key_statements(
        directory.path(),
        CATALOG_NAME,
        &pinned(&signer, None),
        Some(&successor.public),
        Some(2),
    )
    .expect("a statement at the revision sequence applies");
    assert!(outcome.change.is_some());
}

#[test]
fn a_statement_newer_than_the_revision_is_refused() {
    let directory = catalog();
    let signer = test_key();
    let successor = test_key();
    rotation(
        directory.path(),
        &signer.public.key_id().to_string(),
        &successor.text,
        3,
        &signer,
    );
    let error = apply_key_statements(
        directory.path(),
        CATALOG_NAME,
        &pinned(&signer, None),
        Some(&successor.public),
        Some(2),
    )
    .expect_err("a statement cannot come from a later revision");
    assert!(
        error
            .to_string()
            .contains("newer than the catalog revision's sequence 2"),
        "{error}"
    );
}

#[test]
fn a_published_statement_from_an_older_revision_stays_history() {
    let directory = catalog();
    let statement_key = test_key();
    let pinned_key = test_key();
    let successor = test_key();
    rotation(
        directory.path(),
        &statement_key.public.key_id().to_string(),
        &successor.text,
        2,
        &statement_key,
    );
    let outcome = apply_key_statements(
        directory.path(),
        CATALOG_NAME,
        &pinned(&pinned_key, None),
        Some(&pinned_key.public),
        Some(5),
    )
    .expect("a statement from an earlier revision adds no trust");
    assert!(outcome.change.is_none());
    assert_eq!(outcome.ignored, vec!["rotation".to_owned()]);
}

#[test]
fn an_applied_statement_republished_from_an_older_revision_stays_history() {
    let directory = catalog();
    let statement_key = test_key();
    let pinned_key = test_key();
    let body = rotation(
        directory.path(),
        &statement_key.public.key_id().to_string(),
        &pinned_key.text,
        1,
        &statement_key,
    );
    let digest = blake3::hash(&body).to_hex().to_string();
    let keys = PinnedKeys {
        signer: &pinned_key.public,
        revocation: None,
        applied: vec![digest.as_str()],
    };
    let outcome = apply_key_statements(
        directory.path(),
        CATALOG_NAME,
        &keys,
        Some(&pinned_key.public),
        Some(4),
    )
    .expect("an applied statement is history");
    assert!(outcome.change.is_none());
    assert_eq!(outcome.ignored, vec!["rotation".to_owned()]);
}

#[test]
fn the_first_sync_accepts_history_and_refuses_a_statement_from_the_future() {
    let directory = catalog();
    let signer = test_key();
    let successor = test_key();
    rotation(
        directory.path(),
        &signer.public.key_id().to_string(),
        &successor.text,
        2,
        &signer,
    );
    let ignored = validate_historical_statements(directory.path(), CATALOG_NAME, Some(4))
        .expect("a statement from an earlier revision is history");
    assert_eq!(ignored, vec!["rotation".to_owned()]);
    let error = validate_historical_statements(directory.path(), CATALOG_NAME, Some(1))
        .expect_err("a statement cannot come from a later revision");
    assert!(
        error
            .to_string()
            .contains("newer than the catalog revision's sequence 1"),
        "{error}"
    );
}
