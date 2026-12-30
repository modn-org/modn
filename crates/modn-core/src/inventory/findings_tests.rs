use super::*;
use crate::inventory::profile_health::{IssueKind, ProfileIssue};
use crate::scan::{ScanReport, ScanRoot};
use std::path::PathBuf;

fn owned(package: &str, path: &str, status: IntegrityStatus) -> OwnedFileCheck {
    OwnedFileCheck {
        package_id: package.into(),
        root: ScanRoot::Game,
        relative_path: path.into(),
        status,
        expected_blake3: String::new(),
        expected_bytes: 0,
    }
}

fn diagnostic(code: &str, severity: &str) -> Diagnostic {
    Diagnostic {
        code: code.into(),
        severity: severity.into(),
        message: "text".into(),
        action: None,
    }
}

fn issue(kind: IssueKind, package: &str, path: &str) -> ProfileIssue {
    ProfileIssue {
        kind,
        path: path.into(),
        package: package.into(),
        detail: String::new(),
        advice: String::new(),
    }
}

fn report(
    owned_files: Vec<OwnedFileCheck>,
    issues: Vec<ProfileIssue>,
    diagnostics: Vec<Diagnostic>,
) -> DoctorReport {
    DoctorReport {
        scan: ScanReport {
            incomplete: false,
            scan_issues: Vec::new(),
            game_id: "demo".into(),
            installation: PathBuf::new(),
            content_root: None,
            redmod_available: false,
            mods: Vec::new(),
            owned_files,
            framework_signals: Vec::new(),
        },
        diagnostics,
        created_directories: Vec::new(),
        profile: Some(ProfileHealth {
            name: "default".into(),
            active: true,
            packages: 2,
            overlapping_files: 0,
            consistent: issues.is_empty(),
            issues,
        }),
        findings: Vec::new(),
    }
    .with_findings()
}

fn lines(report: &DoctorReport) -> Vec<String> {
    report
        .findings
        .iter()
        .map(|finding| {
            format!(
                "{:?} {} {} {}",
                finding.severity,
                finding.code,
                finding.package.as_deref().unwrap_or("-"),
                finding.files
            )
        })
        .collect()
}

#[test]
fn a_healthy_game_has_no_finding() {
    let files = vec![
        owned("alpha", "a", IntegrityStatus::Intact),
        owned("alpha", "b", IntegrityStatus::Present),
    ];
    assert_eq!(report(files, Vec::new(), Vec::new()).findings, []);
}

#[test]
fn damaged_files_count_for_each_mod_and_kind() {
    let files = vec![
        owned("beta", "a", IntegrityStatus::Modified),
        owned("beta", "b", IntegrityStatus::Missing),
        owned("alpha", "c", IntegrityStatus::Missing),
        owned("beta", "d", IntegrityStatus::Missing),
        owned("alpha", "e", IntegrityStatus::Unsafe),
        owned("alpha", "f", IntegrityStatus::Unreadable),
    ];
    assert_eq!(
        lines(&report(files, Vec::new(), Vec::new())),
        [
            "Problem OWNED_FILE_MISSING alpha 1",
            "Problem OWNED_FILE_MISSING beta 2",
            "Problem OWNED_FILE_UNREADABLE alpha 1",
            "Problem OWNED_FILE_UNSAFE alpha 1",
            "Warning OWNED_FILE_MODIFIED beta 1",
        ]
    );
}

#[test]
fn profile_issues_count_for_each_mod() {
    let issues = vec![
        issue(IssueKind::WinnerMismatch, "alpha", "a"),
        issue(IssueKind::WinnerMismatch, "alpha", "b"),
        issue(IssueKind::ShadowedClaimUnrecoverable, "beta", "a"),
        issue(IssueKind::OtherProfileArchiveMissing, "beta", "c"),
        issue(IssueKind::RequiredPackageOff, "gamma", ""),
        issue(IssueKind::RequiredPackageOff, "gamma", ""),
    ];
    assert_eq!(
        lines(&report(Vec::new(), issues, Vec::new())),
        [
            "Problem REQUIRED_PACKAGE_OFF gamma 0",
            "Problem WINNER_MISMATCH alpha 2",
            "Warning OTHER_PROFILE_ARCHIVE_MISSING beta 1",
            "Warning SHADOWED_CLAIM_UNRECOVERABLE beta 1",
        ]
    );
}

#[test]
fn a_file_that_two_other_profiles_need_counts_once() {
    let issues = vec![
        issue(IssueKind::OtherProfileArchiveMissing, "alpha", "a"),
        issue(IssueKind::OtherProfileArchiveMissing, "alpha", "a"),
        issue(IssueKind::OtherProfileArchiveMissing, "alpha", "b"),
    ];
    assert_eq!(
        lines(&report(Vec::new(), issues, Vec::new())),
        ["Warning OTHER_PROFILE_ARCHIVE_MISSING alpha 2"]
    );
}

#[test]
fn a_module_finding_keeps_its_code_and_severity() {
    let diagnostics = vec![
        diagnostic("REDMOD_NOT_FOUND", "info"),
        diagnostic("CET_NOT_INSTALLED", "warning"),
        diagnostic("CET_NOT_INSTALLED", "warning"),
        diagnostic("BROKEN", "error"),
        diagnostic("NEW", "a severity from a newer module"),
    ];
    assert_eq!(
        lines(&report(Vec::new(), Vec::new(), diagnostics)),
        [
            "Problem BROKEN - 0",
            "Warning CET_NOT_INSTALLED - 0",
            "Warning NEW - 0",
            "Info REDMOD_NOT_FOUND - 0",
        ]
    );
}

#[test]
fn a_module_summary_of_owned_files_does_not_repeat_them() {
    let files = vec![owned("alpha", "a", IntegrityStatus::Missing)];
    let diagnostics = vec![
        diagnostic("OWNED_FILE_MISSING", "warning"),
        diagnostic("CONTENT_ROOT_OWNED_FILE_MISSING", "warning"),
    ];
    assert_eq!(
        lines(&report(files, Vec::new(), diagnostics)),
        ["Problem OWNED_FILE_MISSING alpha 1"]
    );
}
