//! Consent sequencing of stacks: prompt order, re-planning and stale stacks.

use super::commit_support::{
    digest, manifest, package, reference_of, CommitFixture, FakeTransport, FetchResolver,
};
use super::sequence_tests::{install_input_for_replan, RecordingPrompter};
use super::update_support::commit;
use crate::acquisition::{CacheUse, SourcePolicy};
use crate::approval::Capabilities;
use crate::catalog_pipeline::{plan_install, PrepareConsent};
use crate::error::{code_of, ErrorCode};
use crate::progress::OperationControl;
use anyhow::Result;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

fn stack_fixture() -> (
    CommitFixture,
    crate::catalog_pipeline::CatalogPlan,
    Vec<PathBuf>,
) {
    let fixture = CommitFixture::new();
    let base = fixture.plugin_zip("base");
    let top = fixture.plugin_zip("top");
    let mut top_manifest = manifest("top", Some(&digest(&top)));
    top_manifest.dependencies = vec!["base".to_owned()];
    fixture.add(&manifest("base", Some(&digest(&base))));
    fixture.add(&top_manifest);
    let snapshot = fixture.snapshot();
    let supplied = vec![base, top];
    let plan = fixture.plan(&snapshot, "top", None, &supplied);
    (fixture, plan, supplied)
}

/// A re-plan closure that rebuilds the stack plan from the same supplied archives.
fn supplied_replan(
    fixture: &CommitFixture,
    supplied: Vec<PathBuf>,
    mutate: impl Fn(&mut crate::catalog_pipeline::CatalogPlan) + 'static,
) -> impl FnOnce(CacheUse) -> Result<crate::catalog_pipeline::CatalogPlan> {
    let snapshot = fixture.snapshot();
    let selected = package(&snapshot, "top");
    let cache = fixture.cache();
    let game = fixture.game().to_path_buf();
    move |cache_use: CacheUse| {
        let mut plan = plan_install(&install_input_for_replan(
            &selected, &snapshot, &cache, &game, &supplied, cache_use,
        ))?;
        mutate(&mut plan);
        Ok(plan)
    }
}

#[test]
fn a_changed_stack_after_the_prompt_is_stale_and_writes_nothing() {
    let (fixture, mut plan, supplied) = stack_fixture();
    let _store = fixture.open_store();
    let cache = fixture.cache();
    let flags = Capabilities::default();
    let control = OperationControl::default();
    let mut prompter = RecordingPrompter::approving();
    let replan = supplied_replan(&fixture, supplied, |changed| {
        changed.order[0].package.package.version = "9.9".to_owned();
    });

    let error = crate::catalog_pipeline::prepare_stack_consent(
        &mut plan,
        PrepareConsent::new(
            None,
            fixture.roots(),
            &flags,
            &[],
            true,
            &cache,
            CacheUse::Reuse,
            &FakeTransport::default(),
            &FetchResolver,
            SourcePolicy::default(),
            &control,
        ),
        &mut prompter,
        replan,
    )
    .expect_err("a changed stack is stale");

    assert_eq!(code_of(&error), Some(ErrorCode::PlanStale));
    assert_eq!(
        prompter.stacks,
        [[reference_of("base"), reference_of("top")]]
    );
    assert_eq!(fixture.count("managed_packages"), 0);
}

#[test]
fn an_unchanged_stack_prepares_a_consent_that_commits() {
    let (fixture, mut plan, supplied) = stack_fixture();
    let cache = fixture.cache();
    let flags = Capabilities::default();
    let control = OperationControl::default();
    let mut prompter = RecordingPrompter::approving();
    let replan = supplied_replan(&fixture, supplied, |_| {});

    let prepared = crate::catalog_pipeline::prepare_stack_consent(
        &mut plan,
        PrepareConsent::new(
            None,
            fixture.roots(),
            &flags,
            &[],
            true,
            &cache,
            CacheUse::Reuse,
            &FakeTransport::default(),
            &FetchResolver,
            SourcePolicy::default(),
            &control,
        ),
        &mut prompter,
        replan,
    )
    .expect("prepared stack consent");

    assert_eq!(
        prompter.stacks,
        [[reference_of("base"), reference_of("top")]]
    );
    assert_eq!(prepared.consent.executables.len(), 2);

    let mut store = fixture.open_store();
    commit(
        &fixture,
        &mut store,
        &plan,
        &prepared.consent,
        &FakeTransport::default(),
        &control,
    )
    .expect("the prepared stack commits");
    assert_eq!(fixture.count("managed_packages"), 2);
}

/// A stack whose dependency archive is pending while the selected archive is supplied.
fn pending_stack_fixture() -> (
    CommitFixture,
    crate::catalog_pipeline::CatalogPlan,
    Vec<PathBuf>,
    Rc<FakeTransport>,
) {
    let fixture = CommitFixture::new();
    let base = fixture.plugin_zip("base");
    let top = fixture.plugin_zip("top");
    let mut top_manifest = manifest("top", Some(&digest(&top)));
    top_manifest.dependencies = vec!["base".to_owned()];
    fixture.add(&manifest("base", Some(&digest(&base))));
    fixture.add(&top_manifest);
    let transport = Rc::new(FakeTransport::default());
    transport.respond(
        "https://example.test/base.zip",
        &fs::read(&base).expect("archive bytes"),
    );
    let snapshot = fixture.snapshot();
    let supplied = vec![base, top.clone()];
    let plan = fixture.plan(&snapshot, "top", None, std::slice::from_ref(&top));
    (fixture, plan, supplied, transport)
}

#[test]
fn a_stack_prompt_runs_before_any_pending_download() {
    let (fixture, mut plan, supplied, transport) = pending_stack_fixture();
    let cache = fixture.cache();
    let flags = Capabilities::default();
    let control = OperationControl::default();
    let mut prompter = RecordingPrompter {
        transport: Some(transport.clone()),
        ..RecordingPrompter::approving()
    };
    let replan = supplied_replan(&fixture, supplied, |_| {});

    let prepared = crate::catalog_pipeline::prepare_stack_consent(
        &mut plan,
        PrepareConsent::new(
            None,
            fixture.roots(),
            &flags,
            &[],
            true,
            &cache,
            CacheUse::Reuse,
            &*transport,
            &FetchResolver,
            SourcePolicy::default(),
            &control,
        ),
        &mut prompter,
        replan,
    )
    .expect("prepared stack consent");

    assert_eq!(prompter.stack_calls_at_prompt, [0]);
    assert_eq!(transport.calls(), ["https://example.test/base.zip"]);
    assert_eq!(prepared.attempts.len(), 1);
}

#[test]
fn a_declined_stack_prompt_downloads_nothing() {
    let (fixture, mut plan, supplied, transport) = pending_stack_fixture();
    let _store = fixture.open_store();
    let cache = fixture.cache();
    let flags = Capabilities::default();
    let control = OperationControl::default();
    let mut prompter = RecordingPrompter {
        transport: Some(transport.clone()),
        approve_stack: false,
        ..RecordingPrompter::approving()
    };
    let replan = supplied_replan(&fixture, supplied, |_| {});

    let error = crate::catalog_pipeline::prepare_stack_consent(
        &mut plan,
        PrepareConsent::new(
            None,
            fixture.roots(),
            &flags,
            &[],
            true,
            &cache,
            CacheUse::Reuse,
            &*transport,
            &FetchResolver,
            SourcePolicy::default(),
            &control,
        ),
        &mut prompter,
        replan,
    )
    .expect_err("a declined stack prompt cancels");

    assert!(
        error.to_string().contains("installation cancelled"),
        "{error}"
    );
    assert_eq!(prompter.stack_calls_at_prompt, [0]);
    assert!(transport.calls().is_empty());
    assert_eq!(fixture.count("managed_packages"), 0);
}
