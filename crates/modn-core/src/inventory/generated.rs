//! Check recorded deploy output files against the game installation.
//!
//! Deploy output is reported, never claimed: these files never enter
//! `managed_files`. This module classifies what a scan found as generated, so
//! it is not counted as unmanaged, and reports drift separately from owned
//! package files and unmanaged entries.

use super::scan_root_path;
use crate::integrity;
use crate::scan::{Diagnostic, IntegrityStatus, ScanReport, ScanRoot};
use crate::state::Store;
use crate::transactions::ownership_key;
use std::collections::HashMap;
use std::path::Path;

/// One recorded generated file and its on-disk status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GeneratedFileCheck {
    pub(crate) root: ScanRoot,
    pub(crate) relative_path: String,
    pub(crate) deploy_id: String,
    pub(crate) status: IntegrityStatus,
    pub(crate) expected_blake3: String,
    pub(crate) expected_bytes: u64,
}

/// Diagnostic code of a generated file that no longer matches its record.
pub(crate) const DRIFT_CODE: &str = "GENERATED_FILE_DRIFT";

/// Check every generated file recorded for `installation`.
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

/// Mark detected entries that a generated file record covers.
///
/// Matching uses the same ownership key and `same_file` proof as owned files.
/// Generated entries keep `managed` false and have no package.
pub(crate) fn apply(
    report: &mut ScanReport,
    checks: &[GeneratedFileCheck],
    game: &Path,
    content: Option<&Path>,
) {
    if checks.is_empty() {
        return;
    }
    let mut matched: HashMap<(ScanRoot, String), Vec<usize>> = HashMap::new();
    for (index, check) in checks.iter().enumerate() {
        matched
            .entry((check.root, ownership_key(&check.relative_path)))
            .or_default()
            .push(index);
    }

    let mut candidates = vec![Vec::<usize>::new(); checks.len()];
    for (detected_index, detected) in report.mods.iter().enumerate() {
        if detected.managed {
            continue;
        }
        let relative = detected.relative_path.to_string_lossy().replace('\\', "/");
        let Some(indices) = matched.get(&(detected.root, ownership_key(&relative))) else {
            continue;
        };
        let Some(base) = scan_root_path(detected.root, game, content) else {
            continue;
        };
        for &check_index in indices {
            let check = &checks[check_index];
            if matches!(
                check.status,
                IntegrityStatus::Missing | IntegrityStatus::Unsafe
            ) {
                continue;
            }
            if check.status == IntegrityStatus::Unreadable {
                if relative == check.relative_path {
                    candidates[check_index].push(detected_index);
                }
            } else if same_file::is_same_file(
                base.join(&check.relative_path),
                base.join(&detected.relative_path),
            )
            .unwrap_or(false)
            {
                candidates[check_index].push(detected_index);
            }
        }
    }

    for (check_index, entries) in candidates.iter().enumerate() {
        let check = &checks[check_index];
        let exact = entries.iter().copied().find(|&index| {
            report.mods[index]
                .relative_path
                .to_string_lossy()
                .replace('\\', "/")
                == check.relative_path
        });
        let selected = exact.or_else(|| (entries.len() == 1).then(|| entries[0]));
        if let Some(detected_index) = selected {
            let detected = &mut report.mods[detected_index];
            if detected.managed {
                continue;
            }
            detected.generated = true;
            detected.package_id = None;
            detected.integrity = Some(check.status);
        }
    }
}

/// Report generated files that are missing, modified or otherwise unsafe.
///
/// The finding is separate from owned package drift and from unmanaged
/// entries, because the remedy differs: a deploy must run again.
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
