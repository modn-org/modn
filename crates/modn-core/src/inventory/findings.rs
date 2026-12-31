//! Doctor results as one flat list with stable codes.
//!
//! The scan, the profile health and the game module each report in their own
//! shape. A program that shows the health of a game needs one list that says
//! what is wrong, how bad it is and which package it is about.

use super::profile_health::ProfileHealth;
use crate::scan::{Diagnostic, DoctorReport, IntegrityStatus, OwnedFileCheck};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

const OWNED_FILE: &str = "OWNED_FILE_";
const CONTENT_FILE_MISSING: &str = "CONTENT_ROOT_OWNED_FILE_MISSING";

/// How much a finding matters, worst first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum FindingSeverity {
    /// A mod does not work, or the game has the wrong files.
    Problem,
    /// Something can fail, now or in a later operation.
    Warning,
    /// Nothing is wrong.
    Info,
}

/// One result of `modn doctor`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[non_exhaustive]
pub struct Finding {
    /// How much the finding matters.
    pub severity: FindingSeverity,
    /// Stable code, such as `OWNED_FILE_MISSING`.
    pub code: String,
    /// Managed package that the finding is about, or `null` for the game.
    pub package: Option<String>,
    /// Different files of the package that have this finding; 0 when it is
    /// not about the files of a package.
    pub files: usize,
}

pub(crate) fn findings(report: &DoctorReport) -> Vec<Finding> {
    let mut findings = file_findings(&report.scan.owned_files);
    findings.extend(report.profile.iter().flat_map(profile_findings));
    findings.extend(
        report
            .diagnostics
            .iter()
            .filter(|diagnostic| !names_owned_files(diagnostic))
            .map(module_finding),
    );
    findings.sort();
    findings.dedup();
    findings
}

fn names_owned_files(diagnostic: &Diagnostic) -> bool {
    diagnostic.code.starts_with(OWNED_FILE) || diagnostic.code == CONTENT_FILE_MISSING
}

fn file_findings(files: &[OwnedFileCheck]) -> Vec<Finding> {
    grouped(
        files
            .iter()
            .filter(|file| !file.status.is_in_place())
            .map(|file| {
                let severity = match file.status {
                    IntegrityStatus::Modified => FindingSeverity::Warning,
                    _ => FindingSeverity::Problem,
                };
                let code = format!("{OWNED_FILE}{}", file.status.as_str().to_uppercase());
                let path = (Some(file.root.label()), file.relative_path.as_str());
                ((severity, code, file.package_id.clone()), Some(path))
            }),
    )
}

fn profile_findings(profile: &ProfileHealth) -> Vec<Finding> {
    use super::profile_health::IssueKind;
    grouped(profile.issues.iter().map(|issue| {
        let severity = match issue.kind {
            IssueKind::WinnerMismatch | IssueKind::RequiredPackageOff => FindingSeverity::Problem,
            _ => FindingSeverity::Warning,
        };
        let code = issue.kind.label().to_uppercase();
        let path = (!issue.path.is_empty()).then_some((None, issue.path.as_str()));
        ((severity, code, issue.package.clone()), path)
    }))
}

type Subject = (FindingSeverity, String, String);
type FilePath<'a> = (Option<&'static str>, &'a str);

fn grouped<'a>(items: impl Iterator<Item = (Subject, Option<FilePath<'a>>)>) -> Vec<Finding> {
    let mut paths: BTreeMap<Subject, BTreeSet<FilePath>> = BTreeMap::new();
    for (subject, path) in items {
        paths.entry(subject).or_default().extend(path);
    }
    paths
        .into_iter()
        .map(|((severity, code, package), files)| Finding {
            severity,
            code,
            package: Some(package),
            files: files.len(),
        })
        .collect()
}

fn module_finding(diagnostic: &Diagnostic) -> Finding {
    let severity = match diagnostic.severity.as_str() {
        "info" => FindingSeverity::Info,
        "error" => FindingSeverity::Problem,
        _ => FindingSeverity::Warning,
    };
    Finding {
        severity,
        code: diagnostic.code.clone(),
        package: None,
        files: 0,
    }
}

#[cfg(test)]
#[path = "findings_tests.rs"]
mod tests;
