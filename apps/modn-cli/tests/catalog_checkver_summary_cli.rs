#[path = "support/checkver_fixture.rs"]
mod checkver_fixture;
#[path = "support/checkver_update_fixture.rs"]
mod checkver_update_fixture;
#[path = "support/main_bucket.rs"]
mod main_bucket;

use checkver_fixture::{json_output, stderr, stdout, Fixture, MockServer};
use checkver_update_fixture::{add_release, manifest_text, server_env, zeros};
use std::collections::BTreeMap;

fn update_fixture() -> (Fixture, MockServer) {
    let fixture = Fixture::new();
    let mut routes = BTreeMap::new();
    add_release(
        &mut routes,
        "alpha",
        "v1.2.0",
        "Alpha-1.2.0.zip",
        Some(b"summary bytes"),
    );
    let server = MockServer::new(routes);
    fixture.write_text(
        "test-game",
        "alpha",
        &manifest_text(
            "alpha",
            "1.0.0",
            "v1.0.0",
            "Alpha-1.0.0.zip",
            &zeros(),
            None,
        ),
    );
    (fixture, server)
}

#[test]
fn human_summary_counts_an_updated_package_only_as_updated() {
    let (fixture, server) = update_fixture();
    let env = server_env(&server);

    let output = fixture.run(&env, &["catalog", "checkver", "--update"]);
    assert!(
        output.status.success(),
        "{}\n{}",
        stderr(&output),
        stdout(&output)
    );
    let text = stdout(&output);
    assert!(
        text.contains("test-game/alpha: updated 1.0.0 -> 1.2.0"),
        "{text}"
    );
    assert!(
        text.contains("Summary: 0 up_to_date, 0 update_available, 0 skipped, 0 error, 1 updated"),
        "{text}"
    );
}

#[test]
fn json_summary_counts_an_updated_package_only_as_updated() {
    let (fixture, server) = update_fixture();
    let env = server_env(&server);

    let output = fixture.run(&env, &["--json", "catalog", "checkver", "--update"]);
    assert!(
        output.status.success(),
        "{}\n{}",
        stderr(&output),
        stdout(&output)
    );
    assert_eq!(stdout(&output).lines().count(), 1);
    let value = json_output(&output);
    assert_eq!(value["packages"][0]["status"], "updated");
    assert_eq!(value["packages"][0]["updated"], true);
    assert_eq!(value["summary"]["update_available"], 0);
    assert_eq!(value["summary"]["up_to_date"], 0);
    assert_eq!(value["summary"]["updated"], 1);
}
