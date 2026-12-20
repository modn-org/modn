//! Update consent sequencing: preflight, download, approval and stale plans.

use super::commit_support::{digest, manifest, package, CommitFixture, GAME};
use super::fixtures::tree;
use super::sequence_tests::{installed_top, installed_top_from, RecordingPrompter, TopFixture};
use super::update_support::{commit, install, plan as default_plan, release, update_facts};
use crate::acquisition::CacheUse;
use crate::approval::{ApprovalRefusal, Capabilities};
use crate::catalog_pipeline::{
    plan_install, preflight_native_injector, prepare_update_consent, review_update, CatalogPlan,
    ConsentInputs, InstallInput, InstallTarget, PlanRefusal, UpdateAcquire,
};
use crate::error::{code_of, ErrorCode};
use anyhow::Result;
use std::fs;
use std::io::Write;
use std::path::PathBuf;

fn executable_archive(fixture: &CommitFixture, file: &str) -> PathBuf {
    let archive = fixture.game().parent().expect("data").join(file);
    let mut writer = zip::ZipWriter::new(fs::File::create(&archive).expect("archive"));
    for (entry, bytes) in [
        ("package/plugins/top.plugin", "v2"),
        ("package/plugins/tools/top.exe", "tool"),
    ] {
        writer
            .start_file(entry, zip::write::SimpleFileOptions::default())
            .expect("entry");
        writer.write_all(bytes.as_bytes()).expect("bytes");
    }
    writer.finish().expect("archive");
    archive
}

fn executable_top() -> TopFixture {
    let fixture = CommitFixture::new();
    let old = fixture.versioned_plugin("top-1.zip", "top", "v1");
    let new = executable_archive(&fixture, "top-2.zip");
    let top = installed_top_from(fixture, old, new);
    top.publish(|target| target.executables = vec!["tools/top.exe".to_owned()]);
    top
}

fn never_replan() -> impl FnOnce(CacheUse) -> Result<CatalogPlan> {
    |_| panic!("a served plan is not re-planned")
}

#[test]
fn preflight_refuses_a_native_update_until_flagged_or_stored() {
    let top = installed_top();
    top.publish(|target| target.native_injector = true);
    let store = top.fixture.readonly_store();
    let plan = top.plan(&store, &[], &Capabilities::default());
    let error = preflight_native_injector(&plan).expect_err("native update refusal");
    assert_eq!(code_of(&error), Some(ErrorCode::NativeInjectorNotAllowed));
    let json = error
        .downcast_ref::<ApprovalRefusal>()
        .expect("approval refusal")
        .as_json();
    assert_eq!(json["mod_id"], "top");
    assert_eq!(json["package"], "main/test-game/top");
    assert_eq!(json["flag"], "--allow-native-injector");
    assert_eq!(json["uncovered"]["native_injector"], true);

    let flags = Capabilities::new(true, Vec::<String>::new());
    let flagged = top.plan(&store, &[], &flags);
    preflight_native_injector(&flagged).expect("the flag approves the native target");

    let mut writable = top.fixture.open_store();
    writable
        .record_approval(
            top.fixture.game(),
            "main",
            "top",
            &Capabilities::new(true, Vec::<String>::new()),
        )
        .expect("stored approval");
    let stored = default_plan(&top.fixture, &writable, "top", &[]);
    preflight_native_injector(&stored).expect("the stored approval covers the update");
}

#[test]
fn preflight_refuses_a_missing_native_dependency_and_ignores_an_installed_one() {
    let fixture = CommitFixture::new();
    let base = fixture.plugin_zip("base");
    let top = fixture.plugin_zip("top");
    let mut base_manifest = manifest("base", Some(&digest(&base)));
    base_manifest.native_injector = true;
    let mut top_manifest = manifest("top", Some(&digest(&top)));
    top_manifest.dependencies = vec!["base".to_owned()];
    fixture.add(&base_manifest);
    fixture.add(&top_manifest);
    let snapshot = fixture.snapshot();
    let plan = fixture.plan(&snapshot, "top", None, std::slice::from_ref(&top));
    let error = preflight_native_injector(&plan).expect_err("missing native dependency");
    assert_eq!(code_of(&error), Some(ErrorCode::NativeInjectorNotAllowed));
    let refusal = error
        .downcast_ref::<ApprovalRefusal>()
        .expect("approval refusal");
    assert_eq!(refusal.as_json()["package"], "main/test-game/base");

    let selected = package(&snapshot, "top");
    let cache = fixture.cache();
    let allowed = plan_install(&InstallInput::new(
        &selected,
        &snapshot,
        None,
        InstallTarget::new(GAME, fixture.game()),
        std::slice::from_ref(&top),
        &cache,
        CacheUse::Reuse,
        ConsentInputs::new(Capabilities::new(true, Vec::<String>::new())),
    ))
    .expect("flagged install plan");
    preflight_native_injector(&allowed).expect("the flag covers the native dependency");

    let mut store = fixture.open_store();
    install(
        &fixture,
        &mut store,
        &base,
        "base",
        release("base", "1.0", Vec::new()),
    );
    drop(store);
    let store = fixture.readonly_store();
    let installed = fixture.plan(&snapshot, "top", Some(&store), std::slice::from_ref(&top));
    assert!(installed
        .refusals
        .iter()
        .all(|refusal| !matches!(refusal, PlanRefusal::NativeInjector { .. })));
    preflight_native_injector(&installed).expect("an installed native dependency needs no flag");
}

#[test]
fn an_up_to_date_native_update_needs_no_preflight_and_reviews_empty() {
    let fixture = CommitFixture::new();
    let old = fixture.versioned_plugin("top-1.zip", "top", "v1");
    let top = installed_top_from(fixture, old.clone(), old);
    top.publish(|target| target.native_injector = true);
    let store = top.fixture.readonly_store();
    let flags = Capabilities::default();
    let mut plan = top.plan(&store, &[], &flags);
    assert!(update_facts(&plan).up_to_date);
    assert!(plan
        .refusals
        .iter()
        .all(|refusal| !matches!(refusal, PlanRefusal::NativeInjector { .. })));
    preflight_native_injector(&plan).expect("up-to-date updates need no native flag");
    let mut prompter = RecordingPrompter::approving();
    let review = top
        .review(&mut plan, &store, &flags, true, &mut prompter)
        .expect("review");
    assert!(review.preview.is_none());
    assert!(review.resolution.is_none());
    assert!(review.pending_executables.is_empty());
    assert!(review.attempts.is_empty());
    assert!(prompter.downloads.is_empty());
    assert!(prompter.updates.is_empty());
}

#[test]
fn update_download_prompt_declines_before_acquisition_and_accepts_with_reuse_replan() {
    let top = installed_top();
    top.publish(|_| {});
    let store = top.fixture.readonly_store();
    let flags = Capabilities::default();
    let mut plan = top.plan(&store, &[], &flags);
    let mut declined = RecordingPrompter {
        approve_download: false,
        ..RecordingPrompter::approving()
    };
    let error = review_update(
        &mut plan,
        top.request(Some(&store), &flags, true),
        UpdateAcquire::AcquireMissing,
        &mut declined,
        never_replan(),
    )
    .expect_err("a declined download cancels");
    assert!(error.to_string().contains("download cancelled"), "{error}");
    assert_eq!(declined.downloads, ["main/test-game/top"]);
    assert!(top.transport.calls().is_empty());
    assert!(plan.order[0].served.is_none());
    assert_eq!(top.fixture.count("managed_packages"), 1);

    let bytes = fs::read(&top.new).expect("archive bytes");
    top.transport
        .respond("https://example.test/top.zip", &bytes);
    let mut prompter = RecordingPrompter::approving();
    let review = review_update(
        &mut plan,
        top.request(Some(&store), &flags, true),
        UpdateAcquire::AcquireMissing,
        &mut prompter,
        |cache_use| {
            assert_eq!(cache_use, CacheUse::Reuse);
            top.plan_with_cache(&store, &[], &flags, cache_use)
        },
    )
    .expect("reviewed update after download");
    assert_eq!(prompter.downloads, ["main/test-game/top"]);
    assert_eq!(top.transport.calls(), ["https://example.test/top.zip"]);
    assert!(plan.order[0].served.is_some());
    assert_eq!(review.attempts.len(), 1);
    assert!(review.preview.as_ref().expect("preview").reviewable());
    assert!(review
        .resolution
        .as_ref()
        .expect("resolution")
        .uncovered
        .is_empty());
    assert!(review.pending_executables.is_empty());
    let prepared = prepare_update_consent(&plan, &review, &mut prompter).expect("consent");
    assert_eq!(prepared.attempts.len(), 1);
    assert_eq!(prompter.updates, [Vec::<String>::new()]);
    let mut writable = top.fixture.open_store();
    commit(
        &top.fixture,
        &mut writable,
        &plan,
        &prepared.consent,
        &top.transport,
        &top.control,
    )
    .expect("the update commits");
    assert_eq!(
        fs::read_to_string(top.fixture.game().join("addons/top.plugin")).expect("updated file"),
        "v2"
    );
}

#[test]
fn an_interactive_update_approves_present_uncovered_executables_and_commits() {
    let top = executable_top();
    let store = top.fixture.readonly_store();
    let flags = Capabilities::default();
    let mut plan = top.plan(&store, std::slice::from_ref(&top.new), &flags);
    let mut prompter = RecordingPrompter::approving();
    let review = top
        .review(&mut plan, &store, &flags, true, &mut prompter)
        .expect("review");
    assert_eq!(review.pending_executables, ["tools/top.exe"]);
    assert_eq!(
        review
            .resolution
            .as_ref()
            .expect("resolution")
            .uncovered
            .executables,
        ["tools/top.exe"]
    );
    let prepared = prepare_update_consent(&plan, &review, &mut prompter).expect("consent");
    assert_eq!(prompter.updates, [["tools/top.exe".to_owned()]]);
    assert_eq!(prepared.consent.executables.len(), 1);
    assert!(prepared.consent.executables[0]
        .executables
        .contains("tools/top.exe"));
    let mut writable = top.fixture.open_store();
    commit(
        &top.fixture,
        &mut writable,
        &plan,
        &prepared.consent,
        &top.transport,
        &top.control,
    )
    .expect("executable update commits");
    assert_eq!(
        fs::read_to_string(top.fixture.game().join("tools/top.exe")).expect("executable"),
        "tool"
    );
    assert!(writable
        .approval(top.fixture.game(), "main", "top")
        .expect("stored approval")
        .is_some_and(|approval| approval.executables.contains("tools/top.exe")));
}

#[test]
fn an_update_prompt_declines_or_non_interactively_refuses_an_uncovered_executable() {
    let top = executable_top();
    let store = top.fixture.readonly_store();
    let flags = Capabilities::default();
    let mut plan = top.plan(&store, std::slice::from_ref(&top.new), &flags);
    let mut refused = RecordingPrompter::default();
    let review = top
        .review(&mut plan, &store, &flags, false, &mut refused)
        .expect("review");
    let error = prepare_update_consent(&plan, &review, &mut refused)
        .expect_err("an uncovered executable refuses without a prompt");
    assert_eq!(code_of(&error), Some(ErrorCode::ApprovalRequired));
    assert!(refused.updates.is_empty());
    assert_eq!(top.fixture.count("managed_packages"), 1);

    let mut plan = top.plan(&store, std::slice::from_ref(&top.new), &flags);
    let mut declined = RecordingPrompter {
        approve_update: false,
        ..RecordingPrompter::approving()
    };
    let review = top
        .review(&mut plan, &store, &flags, true, &mut declined)
        .expect("review");
    let before = tree(top.fixture.game());
    let error = prepare_update_consent(&plan, &review, &mut declined)
        .expect_err("a declined update cancels");
    assert!(error.to_string().contains("update cancelled"), "{error}");
    assert_eq!(declined.updates, [["tools/top.exe".to_owned()]]);
    assert_eq!(tree(top.fixture.game()), before);
    assert_eq!(top.fixture.count("managed_packages"), 1);
}

#[test]
fn prepare_update_consent_refuses_an_uncovered_native_injector_before_prompting() {
    let top = installed_top();
    top.publish(|target| target.native_injector = true);
    let store = top.fixture.readonly_store();
    let flags = Capabilities::default();
    let mut plan = top.plan(&store, std::slice::from_ref(&top.new), &flags);
    let mut prompter = RecordingPrompter::approving();
    let review = top
        .review(&mut plan, &store, &flags, true, &mut prompter)
        .expect("review");
    assert!(
        review
            .resolution
            .as_ref()
            .expect("resolution")
            .uncovered
            .native_injector
    );
    let error = prepare_update_consent(&plan, &review, &mut prompter)
        .expect_err("an uncovered native injector refuses even interactively");
    assert_eq!(code_of(&error), Some(ErrorCode::NativeInjectorNotAllowed));
    let refusal = error
        .downcast_ref::<ApprovalRefusal>()
        .expect("approval refusal");
    assert_eq!(refusal.as_json()["flag"], "--allow-native-injector");
    assert!(prompter.updates.is_empty());
}

#[test]
fn a_changed_installed_package_after_update_consent_is_stale_and_writes_nothing() {
    let top = installed_top();
    top.publish(|_| {});
    let store = top.fixture.readonly_store();
    let flags = Capabilities::default();
    let mut plan = top.plan(&store, std::slice::from_ref(&top.new), &flags);
    let mut prompter = RecordingPrompter::approving();
    let review = top
        .review(&mut plan, &store, &flags, false, &mut prompter)
        .expect("review");
    let prepared = prepare_update_consent(&plan, &review, &mut prompter).expect("consent");
    drop(store);
    rusqlite::Connection::open(top.fixture.state_path())
        .expect("state")
        .execute(
            "UPDATE managed_files SET relative_path='addons/moved.plugin' WHERE package_id=?1",
            [&top.installed.id],
        )
        .expect("changed installed state");
    let before = tree(top.fixture.game());
    let mut writable = top.fixture.open_store();
    let error = commit(
        &top.fixture,
        &mut writable,
        &plan,
        &prepared.consent,
        &top.transport,
        &top.control,
    )
    .expect_err("stale update refused");
    assert_eq!(code_of(&error), Some(ErrorCode::PlanStale), "{error:#}");
    assert_eq!(tree(top.fixture.game()), before);
    assert_eq!(top.fixture.count("managed_packages"), 1);
    assert_eq!(top.fixture.count("managed_files"), 1);
    for table in [
        "pending_transactions",
        "pending_files",
        "pending_links",
        "pending_stacks",
    ] {
        assert_eq!(top.fixture.count(table), 0, "{table}");
    }
}

#[test]
fn only_declared_unapproved_installed_executables_are_pending() {
    let owned = |paths: &[&str]| paths.iter().map(|&p| p.to_owned()).collect::<Vec<_>>();
    let declared = owned(&[
        "engine/tools/a.exe",
        "engine/tools/b.exe",
        "engine/tools/absent.exe",
    ]);
    let explicit = owned(&["engine/tools/a.exe", "engine/tools/undeclared.exe"]);
    let destinations = [
        "engine/tools/a.exe",
        "engine/tools/b.exe",
        "engine/tools/undeclared.exe",
        "engine/tools/other.exe",
        "r6/scripts/mod.reds",
    ];
    assert_eq!(
        super::super::update_sequence::pending_executables(&declared, &explicit, &destinations),
        ["engine/tools/b.exe"]
    );
    assert!(
        super::super::update_sequence::pending_executables(&[], &explicit, &destinations)
            .is_empty()
    );
}
