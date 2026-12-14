//! Consent sequencing: prompts, acquisition, re-planning and stale stacks.

use super::commit_support::{
    digest, manifest, package, reference_of, CommitFixture, FakeTransport, FetchResolver, GAME,
};
use super::update_support::commit;
use crate::acquisition::{CacheUse, SourcePolicy};
use crate::approval::Capabilities;
use crate::catalog_pipeline::{
    plan_install, preview_catalog_install, ConsentInputs, DownloadPrompt, InstallPrompter,
    InstallTarget, PrepareConsent, ReleasePrompt, StackPrompt,
};
use crate::error::{code_of, ErrorCode};
use crate::progress::OperationControl;
use anyhow::Result;
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Default)]
struct RecordingPrompter {
    downloads: Vec<String>,
    releases: Vec<Vec<String>>,
    stacks: Vec<Vec<String>>,
    stack_calls_at_prompt: Vec<usize>,
    transport: Option<Rc<FakeTransport>>,
    approve_download: bool,
    approve_release: bool,
    approve_stack: bool,
}

impl RecordingPrompter {
    fn approving() -> Self {
        Self {
            approve_download: true,
            approve_release: true,
            approve_stack: true,
            ..Self::default()
        }
    }
}

impl InstallPrompter for RecordingPrompter {
    fn confirm_download(&mut self, prompt: &DownloadPrompt<'_>) -> Result<bool> {
        self.downloads.push(prompt.reference.to_string());
        Ok(self.approve_download)
    }

    fn confirm_release(&mut self, prompt: &ReleasePrompt<'_>) -> Result<bool> {
        self.releases.push(prompt.executables.to_vec());
        Ok(self.approve_release)
    }

    fn confirm_stack(&mut self, prompt: &StackPrompt<'_>) -> Result<bool> {
        if let Some(transport) = &self.transport {
            self.stack_calls_at_prompt.push(transport.calls().len());
        }
        self.stacks.push(
            prompt
                .members
                .iter()
                .map(|member| member.reference.to_string())
                .collect(),
        );
        Ok(self.approve_stack)
    }
}

fn executable_top(fixture: &CommitFixture) -> PathBuf {
    let archive = fixture
        .game()
        .parent()
        .expect("data directory")
        .join("tool.zip");
    {
        let mut writer = zip::ZipWriter::new(std::fs::File::create(&archive).expect("archive"));
        writer
            .start_file(
                "package/plugins/tools/top.exe",
                zip::write::SimpleFileOptions::default(),
            )
            .expect("archive entry");
        writer.write_all(b"tool-bytes").expect("entry bytes");
        writer.finish().expect("archive");
    }
    let mut top = manifest("top", Some(&digest(&archive)));
    top.executables = vec!["tools/top.exe".to_owned()];
    fixture.add(&top);
    archive
}

fn never_replan() -> impl FnOnce(CacheUse) -> anyhow::Result<crate::catalog_pipeline::CatalogPlan> {
    |_| panic!("a served plan is not re-planned")
}

#[test]
fn an_interactive_release_approves_its_present_executables() {
    let fixture = CommitFixture::new();
    let archive = executable_top(&fixture);
    let snapshot = fixture.snapshot();
    let mut plan = fixture.plan(&snapshot, "top", None, std::slice::from_ref(&archive));
    let cache = fixture.cache();
    let flags = Capabilities::default();
    let control = OperationControl::default();
    let mut prompter = RecordingPrompter::approving();

    let prepared = crate::catalog_pipeline::prepare_release_consent(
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
        never_replan(),
    )
    .expect("prepared consent");

    assert!(prompter.downloads.is_empty());
    assert_eq!(prompter.releases, [["tools/top.exe".to_owned()]]);
    assert!(prepared.attempts.is_empty());
    assert_eq!(prepared.consent.executables.len(), 1);
    assert!(prepared.consent.executables[0]
        .executables
        .contains("tools/top.exe"));

    let mut store = fixture.open_store();
    commit(
        &fixture,
        &mut store,
        &plan,
        &prepared.consent,
        &FakeTransport::default(),
        &control,
    )
    .expect("the prepared consent commits");
    assert_eq!(fixture.count("managed_packages"), 1);
}

#[test]
fn a_non_interactive_release_refuses_an_uncovered_executable() {
    let fixture = CommitFixture::new();
    let archive = executable_top(&fixture);
    let snapshot = fixture.snapshot();
    let mut plan = fixture.plan(&snapshot, "top", None, std::slice::from_ref(&archive));
    let cache = fixture.cache();
    let flags = Capabilities::default();
    let control = OperationControl::default();
    let mut prompter = RecordingPrompter::default();

    let error = crate::catalog_pipeline::prepare_release_consent(
        &mut plan,
        PrepareConsent::new(
            None,
            fixture.roots(),
            &flags,
            &[],
            false,
            &cache,
            CacheUse::Reuse,
            &FakeTransport::default(),
            &FetchResolver,
            SourcePolicy::default(),
            &control,
        ),
        &mut prompter,
        never_replan(),
    )
    .expect_err("an uncovered executable refuses without a prompt");

    assert_eq!(code_of(&error), Some(ErrorCode::ApprovalRequired));
    assert!(prompter.releases.is_empty());
}

#[test]
fn a_declined_release_prompt_cancels_the_install() {
    let fixture = CommitFixture::new();
    let _store = fixture.open_store();
    let archive = executable_top(&fixture);
    let snapshot = fixture.snapshot();
    let mut plan = fixture.plan(&snapshot, "top", None, std::slice::from_ref(&archive));
    let cache = fixture.cache();
    let flags = Capabilities::default();
    let control = OperationControl::default();
    let mut prompter = RecordingPrompter {
        approve_release: false,
        ..RecordingPrompter::approving()
    };

    let error = crate::catalog_pipeline::prepare_release_consent(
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
        never_replan(),
    )
    .expect_err("a declined prompt cancels");

    assert!(
        error.to_string().contains("installation cancelled"),
        "{error}"
    );
    assert_eq!(fixture.count("managed_packages"), 0);
}

#[test]
fn a_declined_download_prompt_cancels_before_any_acquisition() {
    let fixture = CommitFixture::new();
    let archive = fixture.plugin_zip("top");
    fixture.add(&manifest("top", Some(&digest(&archive))));
    let snapshot = fixture.snapshot();
    let mut plan = fixture.plan(&snapshot, "top", None, &[]);
    let cache = fixture.cache();
    let flags = Capabilities::default();
    let control = OperationControl::default();
    let transport = FakeTransport::default();
    let mut prompter = RecordingPrompter {
        approve_download: false,
        ..RecordingPrompter::approving()
    };

    let error = crate::catalog_pipeline::prepare_release_consent(
        &mut plan,
        PrepareConsent::new(
            None,
            fixture.roots(),
            &flags,
            &[],
            true,
            &cache,
            CacheUse::Reuse,
            &transport,
            &FetchResolver,
            SourcePolicy::default(),
            &control,
        ),
        &mut prompter,
        never_replan(),
    )
    .expect_err("a declined download cancels");

    assert!(error.to_string().contains("download cancelled"), "{error}");
    assert_eq!(prompter.downloads, [reference_of("top")]);
    assert!(transport.calls().is_empty());
}

#[test]
fn an_accepted_download_acquires_replans_from_the_cache_and_prepares() {
    let fixture = CommitFixture::new();
    let archive = fixture.plugin_zip("top");
    fixture.add(&manifest("top", Some(&digest(&archive))));
    let snapshot = fixture.snapshot();
    let selected = package(&snapshot, "top");
    let mut plan = fixture.plan(&snapshot, "top", None, &[]);
    let cache = fixture.cache();
    let flags = Capabilities::default();
    let control = OperationControl::default();
    let transport = FakeTransport::default();
    transport.respond(
        "https://example.test/top.zip",
        &fs::read(&archive).expect("archive bytes"),
    );
    let mut prompter = RecordingPrompter::approving();
    let replan_cache = fixture.cache();
    let game = fixture.game().to_path_buf();
    let replan = move |cache_use: CacheUse| {
        assert_eq!(cache_use, CacheUse::Reuse);
        plan_install(&install_input_for_replan(
            &selected,
            &snapshot,
            &replan_cache,
            &game,
            &[],
            cache_use,
        ))
    };

    let prepared = crate::catalog_pipeline::prepare_release_consent(
        &mut plan,
        PrepareConsent::new(
            None,
            fixture.roots(),
            &flags,
            &[],
            true,
            &cache,
            CacheUse::Reuse,
            &transport,
            &FetchResolver,
            SourcePolicy::default(),
            &control,
        ),
        &mut prompter,
        replan,
    )
    .expect("prepared consent after acquisition");

    assert_eq!(prompter.downloads, [reference_of("top")]);
    assert_eq!(transport.calls(), ["https://example.test/top.zip"]);
    assert!(
        plan.order[0].served.is_some(),
        "the re-plan serves the archive"
    );
    assert_eq!(prepared.attempts.len(), 1);

    let archives: BTreeMap<String, PathBuf> = plan
        .order
        .iter()
        .filter_map(|planned| {
            planned
                .served
                .as_ref()
                .map(|served| (planned.package.reference().to_string(), served.path.clone()))
        })
        .collect();
    let previews =
        preview_catalog_install(None, fixture.roots(), &plan, &archives, &[]).expect("preview");
    prepared
        .consent
        .check(&plan, &previews)
        .expect("the prepared consent matches the re-planned plan");
}

fn install_input_for_replan<'a>(
    selected: &'a crate::buckets::BucketPackage,
    snapshot: &'a crate::buckets::BucketSnapshot,
    cache: &'a crate::acquisition::ArchiveCache,
    game: &'a std::path::Path,
    supplied: &'a [PathBuf],
    cache_use: CacheUse,
) -> crate::catalog_pipeline::InstallInput<'a> {
    crate::catalog_pipeline::InstallInput::new(
        selected,
        snapshot,
        None,
        InstallTarget::new(GAME, game),
        supplied,
        cache,
        cache_use,
        ConsentInputs::default(),
    )
}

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
