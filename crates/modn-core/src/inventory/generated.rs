use super::{attribute, RecordedEntry};
use crate::integrity;
use crate::scan::{Diagnostic, IntegrityStatus, ScanReport, ScanRoot};
use crate::state::Store;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GeneratedFileCheck {
    pub(crate) root: ScanRoot,
    pub(crate) relative_path: String,
    pub(crate) deploy_id: String,
    pub(crate) status: IntegrityStatus,
    pub(crate) expected_blake3: String,
    pub(crate) expected_bytes: u64,
}

pub(crate) const DRIFT_CODE: &str = "GENERATED_FILE_DRIFT";

pub(crate) fn checks(
    store: &Store,
    installation: &Path,
    roots: &integrity::FileRoots<'_>,
) -> anyhow::Result<Vec<GeneratedFileCheck>> {
    let mut checks: Vec<GeneratedFileCheck> = store
        .generated_files(installation)?
        .into_iter()
        .map(|record| {
            let (root, status) = match ScanRoot::from_label(&record.root) {
                Some(ScanRoot::Content) => {
                    let status = match roots.content {
                        Some(content) => integrity::verify_generated(
                            content,
                            &record.relative_path,
                            record.bytes,
                            &record.blake3,
                        ),
                        None => roots.content_unavailable,
                    };
                    (ScanRoot::Content, status)
                }
                Some(ScanRoot::Game) => (
                    ScanRoot::Game,
                    integrity::verify_generated(
                        roots.game,
                        &record.relative_path,
                        record.bytes,
                        &record.blake3,
                    ),
                ),
                None => (ScanRoot::Game, IntegrityStatus::Unsafe),
            };
            GeneratedFileCheck {
                root,
                relative_path: record.relative_path,
                deploy_id: record.deploy_id,
                status,
                expected_blake3: record.blake3,
                expected_bytes: record.bytes,
            }
        })
        .collect();
    checks.sort_by(|a, b| {
        a.root
            .order()
            .cmp(&b.root.order())
            .then(a.relative_path.cmp(&b.relative_path))
    });
    Ok(checks)
}

pub(crate) fn apply(
    report: &mut ScanReport,
    checks: &[GeneratedFileCheck],
    game: &Path,
    content: Option<&Path>,
) {
    if checks.is_empty() {
        return;
    }
    let records: Vec<RecordedEntry<'_, _>> = checks
        .iter()
        .map(|check| RecordedEntry {
            record: check,
            root: check.root,
            relative_path: &check.relative_path,
            status: check.status,
        })
        .collect();
    attribute(
        &mut report.mods,
        &records,
        game,
        content,
        |detected, check| {
            detected.generated = true;
            detected.package_id = None;
            detected.integrity = Some(check.status);
        },
    );
}

pub(crate) fn drift_diagnostics(checks: &[GeneratedFileCheck]) -> Vec<Diagnostic> {
    let drifted: Vec<&GeneratedFileCheck> = checks
        .iter()
        .filter(|check| !check.status.is_in_place())
        .collect();
    if drifted.is_empty() {
        return Vec::new();
    }
    let missing = drifted
        .iter()
        .filter(|check| check.status == IntegrityStatus::Missing)
        .count();
    let modified = drifted
        .iter()
        .filter(|check| check.status == IntegrityStatus::Modified)
        .count();
    let other = drifted.len() - missing - modified;
    let mut parts = Vec::new();
    if missing > 0 {
        parts.push(format!("{missing} missing"));
    }
    if modified > 0 {
        parts.push(format!("{modified} BLAKE3-modified"));
    }
    if other > 0 {
        parts.push(format!("{other} unsafe or unreadable"));
    }
    let mut paths: Vec<String> = drifted
        .iter()
        .take(3)
        .map(|check| match check.root {
            ScanRoot::Content => format!("content/{}", check.relative_path),
            ScanRoot::Game => check.relative_path.clone(),
        })
        .collect();
    if drifted.len() > paths.len() {
        paths.push(format!("and {} more", drifted.len() - paths.len()));
    }
    vec![Diagnostic {
        code: DRIFT_CODE.into(),
        severity: "warning".into(),
        message: format!(
            "{} deploy-generated file(s) no longer match the deploy record: {} ({}).",
            drifted.len(),
            parts.join(", "),
            paths.join(", ")
        ),
        action: Some(
            "Run the game's deploy command again to regenerate these files, or undo the deploy \
             that produced them."
                .into(),
        ),
    }]
}

#[cfg(test)]
#[path = "generated_tests.rs"]
mod tests;
