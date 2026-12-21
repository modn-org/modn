use super::support::{
    assert_no_secrets, child_root, error_of, expires, nxm_link, premium_link, run_child,
    scan_state_tree, uncataloged_responses, with_api_key, with_missing_key, zip_bytes, Fixture,
    FILE_ID, MOD_ID, UPSTREAM_NAME, UPSTREAM_VERSION,
};
use crate::download::nexus_download;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const DIRECT_FILE: u64 = FILE_ID + 41;
const DIRECT_CDN: &str = "https://nexus-cdn.com/files/DirectMod.zip?token=SECRETCDN789";
const FOMOD_CDN: &str = "https://nexus-cdn.com/files/FomodMod.zip?token=SECRETCDN789";
const FOMOD_CONFIG: &str = r#"<config>
  <installSteps order="Explicit">
    <installStep name="Main">
      <optionalFileGroups>
        <group name="Size" type="SelectExactlyOne">
          <plugins order="Explicit">
            <plugin name="Small">
              <description/>
              <files><file source="opt\small.plugin" destination="package\plugins\nexus.plugin"/></files>
              <typeDescriptor><type name="Recommended"/></typeDescriptor>
            </plugin>
            <plugin name="Large">
              <description/>
              <files><file source="opt\large.plugin" destination="package\plugins\nexus.plugin"/></files>
              <typeDescriptor><type name="Optional"/></typeDescriptor>
            </plugin>
          </plugins>
        </group>
      </optionalFileGroups>
    </installStep>
  </installSteps>
</config>"#;

fn plugin_archive(payload: &[u8]) -> Vec<u8> {
    zip_bytes(&[("Demo/package/plugins/nexus.plugin", payload)])
}

fn fomod_archive() -> Vec<u8> {
    zip_bytes(&[
        ("fomod/ModuleConfig.xml", FOMOD_CONFIG.as_bytes()),
        ("opt/small.plugin", b"small".as_slice()),
        ("opt/large.plugin", b"large".as_slice()),
    ])
}

fn between<'a>(text: &'a str, begin: &str, end: &str) -> &'a str {
    let start = text.find(begin).expect("begin marker") + begin.len();
    let stop = text[start..].find(end).expect("end marker") + start;
    text[start..stop].trim()
}

fn combined(output: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

type ProvenanceRow = (String, i64, i64, String, Option<String>, Option<String>);

fn provenance(root: &Path) -> Vec<ProvenanceRow> {
    let db = rusqlite::Connection::open(root.join("state.sqlite")).expect("state database");
    let mut stmt = db
        .prepare(
            "SELECT game_domain, mod_id, file_id, file_name, upstream_name, upstream_version \
             FROM nexus_provenance ORDER BY package_id",
        )
        .expect("provenance query");
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
            ))
        })
        .expect("provenance rows");
    rows.collect::<Result<Vec<_>, _>>()
        .expect("provenance values")
}

fn package_id(root: &Path) -> String {
    let db = rusqlite::Connection::open(root.join("state.sqlite")).expect("state database");
    db.query_row("SELECT id FROM managed_packages", [], |row| row.get(0))
        .expect("package id")
}

#[test]
fn uncataloged_resolve_reports_the_declared_game_without_secrets() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = temp.path().join("manager");
    let output = run_child("nexus_fixture_tests::direct::resolve_child", &root, &[]);
    assert!(
        output.status.success(),
        "child failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = combined(&output);
    assert_no_secrets(&text);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let value: Value =
        serde_json::from_str(between(&stdout, "RESOLVE_JSON_BEGIN", "RESOLVE_JSON_END"))
            .expect("uncataloged resolve JSON");
    assert_eq!(
        value,
        json!({
            "game_domain": "cyberpunk2077", "mod_id": MOD_ID, "file_id": DIRECT_FILE,
            "game": "test-game", "matches": []
        })
    );
    assert!(
        stdout.contains("no catalog release for Nexus mod"),
        "{stdout}"
    );
    assert!(stdout.contains("game: test-game"), "{stdout}");
    let cataloged: Value = serde_json::from_str(between(
        &stdout,
        "RESOLVE_CATALOG_BEGIN",
        "RESOLVE_CATALOG_END",
    ))
    .expect("cataloged resolve JSON");
    assert_eq!(cataloged["game"], "test-game");
    assert_eq!(
        cataloged["matches"][0]["selector"],
        "fixture/test-game/nexusmod"
    );
    assert_eq!(cataloged["matches"][0]["current"], true);
}

#[test]
#[ignore = "spawned by uncataloged_resolve_reports_the_declared_game_without_secrets"]
fn resolve_child() {
    let Some(root) = child_root() else {
        return;
    };
    let fixture = Fixture::at(root, b"v1");
    let expires = expires();
    println!("RESOLVE_JSON_BEGIN");
    fixture
        .nexus_run(&["--json", "nxm", "resolve", &nxm_link(DIRECT_FILE, expires)])
        .expect("uncataloged resolve");
    println!("RESOLVE_JSON_END");
    fixture
        .nexus_run(&["nxm", "resolve", &nxm_link(DIRECT_FILE, expires)])
        .expect("uncataloged text resolve");
    println!("RESOLVE_CATALOG_BEGIN");
    fixture
        .nexus_run(&["--json", "nxm", "resolve", &nxm_link(FILE_ID, expires)])
        .expect("cataloged resolve");
    println!("RESOLVE_CATALOG_END");
}

#[test]
fn direct_dry_run_download_emits_a_reviewable_plan_and_the_review_installs() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = temp.path().join("manager");
    let dry = run_child("nexus_fixture_tests::direct::dry_run_child", &root, &[]);
    assert!(
        dry.status.success(),
        "dry-run child failed: {}",
        String::from_utf8_lossy(&dry.stderr)
    );
    assert_no_secrets(&combined(&dry));
    let stdout = String::from_utf8_lossy(&dry.stdout);
    let plan_text = between(&stdout, "PLAN_JSON_BEGIN", "PLAN_JSON_END");
    let document =
        modn_core::plan_document::PlanDocument::decode(plan_text).expect("plan document");
    assert!(document.reviewable(), "plan is not reviewable: {plan_text}");
    let plan: Value = serde_json::from_str(plan_text).expect("plan JSON");
    assert_eq!(plan["operations"][0]["destination"], "addons/nexus.plugin");
    assert!(!temp.path().join("game/addons").exists());

    let commit = run_child(
        "nexus_fixture_tests::direct::commit_child",
        &root,
        &[("MODN_DIRECT_REVIEW", document.review_identity().as_str())],
    );
    assert!(
        commit.status.success(),
        "commit child failed: {}",
        String::from_utf8_lossy(&commit.stderr)
    );
    assert_no_secrets(&combined(&commit));
    let commit_stdout = String::from_utf8_lossy(&commit.stdout);
    let installed: Value = serde_json::from_str(between(
        &commit_stdout,
        "INSTALL_JSON_BEGIN",
        "INSTALL_JSON_END",
    ))
    .expect("install JSON");
    let operation_id = installed["operation_id"]
        .as_str()
        .expect("direct install names its committed operation");
    assert!(!operation_id.is_empty());
    let history: Value = serde_json::from_str(between(
        &commit_stdout,
        "HISTORY_JSON_BEGIN",
        "HISTORY_JSON_END",
    ))
    .expect("history JSON");
    let operation = &history.as_array().expect("history array")[0];
    assert_eq!(operation["id"], operation_id);
    assert_eq!(operation["kind"], "install");
    let package = &operation["packages"][0];
    assert_eq!(package["mod_id"], "DirectMod");
    let release = &package["release_after"];
    assert_eq!(release["version"], UPSTREAM_VERSION);
    assert_eq!(release["source"]["kind"], "nexus");
    assert_eq!(release["source"]["game_domain"], "cyberpunk2077");
    assert_eq!(release["source"]["mod_id"], MOD_ID);
    assert_eq!(release["source"]["file_id"], DIRECT_FILE);
    assert_eq!(release["source"]["file_name"], "DirectMod.zip");
    assert_eq!(release["nexus"]["game_domain"], "cyberpunk2077");
    assert_eq!(release["nexus"]["mod_id"], MOD_ID);
    assert_eq!(release["nexus"]["file_id"], DIRECT_FILE);
    assert_eq!(release["nexus"]["file_name"], "DirectMod.zip");
    let listed: Value =
        serde_json::from_str(between(&commit_stdout, "LIST_JSON_BEGIN", "LIST_JSON_END"))
            .expect("list JSON");
    let nexus = &listed.as_array().expect("package array")[0]["nexus"];
    assert_eq!(nexus["game_domain"], "cyberpunk2077");
    assert_eq!(nexus["mod_id"], MOD_ID);
    assert_eq!(nexus["file_id"], DIRECT_FILE);
    assert_eq!(nexus["file_name"], "DirectMod.zip");
    assert_eq!(nexus["upstream_name"], UPSTREAM_NAME);
    assert_eq!(nexus["upstream_version"], UPSTREAM_VERSION);

    assert_eq!(
        fs::read(temp.path().join("game/addons/nexus.plugin")).expect("installed file"),
        b"direct-v1"
    );
    assert_eq!(provenance(&root).len(), 1);
    scan_state_tree(&root);
}

#[test]
#[ignore = "spawned by direct_dry_run_download_emits_a_reviewable_plan_and_the_review_installs"]
fn dry_run_child() {
    let Some(root) = child_root() else {
        return;
    };
    let fixture = Fixture::at(root, b"v1");
    let body = plugin_archive(b"direct-v1");
    nexus_download::set_responses(uncataloged_responses(
        DIRECT_FILE,
        Some(expires()),
        "DirectMod.zip",
        DIRECT_CDN,
        &body,
    ));
    println!("PLAN_JSON_BEGIN");
    with_api_key(|| {
        fixture.nexus_run(&[
            "--json",
            "install",
            &nxm_link(DIRECT_FILE, expires()),
            "--path",
            fixture.path(),
            "--dry-run",
            "--download",
        ])
    })
    .expect("direct dry run");
    println!("PLAN_JSON_END");
}

#[test]
#[ignore = "spawned by direct_dry_run_download_emits_a_reviewable_plan_and_the_review_installs"]
fn commit_child() {
    let Some(root) = child_root() else {
        return;
    };
    let Some(review) = std::env::var_os("MODN_DIRECT_REVIEW") else {
        return;
    };
    let fixture = Fixture::open(root);
    let body = plugin_archive(b"direct-v1");
    nexus_download::set_responses(uncataloged_responses(
        DIRECT_FILE,
        Some(expires()),
        "DirectMod.zip",
        DIRECT_CDN,
        &body,
    ));
    println!("INSTALL_JSON_BEGIN");
    with_api_key(|| {
        fixture.nexus_run(&[
            "--json",
            "install",
            &nxm_link(DIRECT_FILE, expires()),
            "--path",
            fixture.path(),
            "--yes",
            "--review",
            &review.to_string_lossy(),
        ])
    })
    .expect("reviewed direct install");
    println!("INSTALL_JSON_END");
    println!("HISTORY_JSON_BEGIN");
    fixture.nexus_run(&["--json", "history"]).expect("history");
    println!("HISTORY_JSON_END");
    println!("LIST_JSON_BEGIN");
    fixture
        .nexus_run(&[
            "--game",
            "test-game",
            "--json",
            "list",
            "--path",
            fixture.path(),
        ])
        .expect("list");
    println!("LIST_JSON_END");
}

#[test]
fn direct_dry_run_without_download_makes_no_requests() {
    let fixture = Fixture::new(b"v1");
    nexus_download::set_responses(BTreeMap::new());
    let message = with_missing_key(|| {
        error_of(fixture.nexus_run(&[
            "install",
            &nxm_link(DIRECT_FILE, expires()),
            "--path",
            fixture.path(),
            "--dry-run",
        ]))
    });
    assert!(message.contains("makes no network requests"), "{message}");
    assert!(nexus_download::requests().is_empty());
    assert!(!fixture.game.join("addons").exists());
}

#[test]
fn direct_acquire_honours_a_cancelled_control_before_any_request() {
    let fixture = Fixture::new(b"v1");
    nexus_download::set_responses(uncataloged_responses(
        DIRECT_FILE,
        None,
        "DirectMod.zip",
        DIRECT_CDN,
        &plugin_archive(b"direct-v1"),
    ));
    let token = modn_core::progress::CancellationToken::new();
    token.cancel();
    let control = modn_core::progress::OperationControl::new(token, |_| {});
    with_api_key(|| {
        let key = crate::nexus_auth::load_key().expect("fixture key");
        let cache =
            modn_core::manager_roots::ManagerRoots::new(&fixture.root, None).archive_cache();
        let file_ref =
            modn_core::acquisition::NexusFileRef::new("cyberpunk2077", MOD_ID, DIRECT_FILE)
                .expect("file ref");
        let error = nexus_download::acquire_uncataloged(
            &cache,
            &file_ref,
            &key,
            None,
            modn_core::acquisition::CacheUse::Reuse,
            expires(),
            &control,
        )
        .expect_err("cancelled acquire must fail");
        assert_eq!(
            modn_core::error::code_of(&error),
            Some(modn_core::error::ErrorCode::Cancelled),
            "{error:#}"
        );
    });
    assert!(nexus_download::requests().is_empty());
}

#[test]
fn premium_direct_link_installs_and_uninstall_removes_its_provenance() {
    let fixture = Fixture::new(b"v1");
    let body = plugin_archive(b"premium-v1");
    nexus_download::set_responses(uncataloged_responses(
        DIRECT_FILE,
        None,
        "DirectMod.zip",
        DIRECT_CDN,
        &body,
    ));
    with_api_key(|| {
        fixture.nexus_run(&[
            "install",
            &premium_link(DIRECT_FILE),
            "--path",
            fixture.path(),
            "--yes",
        ])
    })
    .expect("premium direct install");
    assert_eq!(
        fs::read(fixture.game.join("addons/nexus.plugin")).expect("installed file"),
        b"premium-v1"
    );
    let rows = provenance(&fixture.root);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].3, "DirectMod.zip");
    let id = package_id(&fixture.root);
    fixture
        .nexus_run(&[
            "--game",
            "test-game",
            "uninstall",
            &id,
            "--path",
            fixture.path(),
            "--yes",
        ])
        .expect("uninstall");
    assert!(!fixture.game.join("addons/nexus.plugin").exists());
    assert!(provenance(&fixture.root).is_empty());
}

#[test]
fn direct_fomod_archive_installs_with_defaults_and_undo_removes_it() {
    let fixture = Fixture::new(b"v1");
    nexus_download::set_responses(uncataloged_responses(
        DIRECT_FILE,
        None,
        "FomodMod.zip",
        FOMOD_CDN,
        &fomod_archive(),
    ));
    with_api_key(|| {
        fixture.nexus_run(&[
            "install",
            &premium_link(DIRECT_FILE),
            "--path",
            fixture.path(),
            "--dry-run",
            "--download",
            "--fomod",
        ])
    })
    .expect("fomod dry run");
    assert!(!fixture.game.join("addons").exists());
    with_api_key(|| {
        fixture.nexus_run(&[
            "install",
            &premium_link(DIRECT_FILE),
            "--path",
            fixture.path(),
            "--yes",
            "--fomod",
        ])
    })
    .expect("fomod install");
    assert_eq!(
        fs::read(fixture.game.join("addons/nexus.plugin")).expect("installed file"),
        b"small"
    );
    assert_eq!(provenance(&fixture.root).len(), 1);
    fixture
        .nexus_run(&[
            "--game",
            "test-game",
            "undo",
            "--path",
            fixture.path(),
            "--yes",
        ])
        .expect("undo");
    assert!(!fixture.game.join("addons/nexus.plugin").exists());
    assert!(provenance(&fixture.root).is_empty());
}
