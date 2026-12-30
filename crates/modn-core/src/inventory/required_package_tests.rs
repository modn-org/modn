use super::profile_health::IssueKind;
use super::profile_health_tests::Fixture;
use rusqlite::params;

fn needs(fixture: &Fixture, package: &str, dependency: &str) {
    fixture
        .store
        .connection
        .execute(
            "INSERT INTO package_dependencies(package_id,dependency_id) VALUES (?1,?2)",
            params![package, dependency],
        )
        .expect("dependency");
}

fn found(fixture: &Fixture) -> Vec<(IssueKind, String, String)> {
    fixture
        .report()
        .issues
        .into_iter()
        .map(|issue| (issue.kind, issue.package, issue.detail))
        .collect()
}

#[test]
fn a_required_package_that_the_active_profile_does_not_use_is_an_issue() {
    let fixture = Fixture::new();
    fixture.profile("spare", false);
    fixture.package("mod", "default", 0, true, &[]);
    fixture.package("used", "default", 1, true, &[]);
    fixture.package("off", "default", 2, false, &[]);
    fixture.package("elsewhere", "spare", 0, true, &[]);
    for dependency in ["used", "off", "elsewhere"] {
        needs(&fixture, "mod", dependency);
        needs(&fixture, "off", dependency);
    }

    let detail = "package mod needs this package".to_owned();
    assert_eq!(
        found(&fixture),
        ["elsewhere", "off"].map(|package| (
            IssueKind::RequiredPackageOff,
            package.to_owned(),
            detail.clone()
        ))
    );
    assert!(!fixture.report().consistent);
}

#[test]
fn a_state_without_a_dependency_table_has_no_such_issue() {
    let fixture = Fixture::new();
    fixture.package("mod", "default", 0, true, &[]);
    fixture
        .store
        .connection
        .execute("DROP TABLE package_dependencies", [])
        .expect("drop");
    assert_eq!(found(&fixture), []);
}
