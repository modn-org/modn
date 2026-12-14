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
pub(super) struct RecordingPrompter {
    pub(super) downloads: Vec<String>,
    pub(super) releases: Vec<Vec<String>>,
    pub(super) stacks: Vec<Vec<String>>,
    pub(super) stack_calls_at_prompt: Vec<usize>,
    pub(super) transport: Option<Rc<FakeTransport>>,
    pub(super) approve_download: bool,
    pub(super) approve_release: bool,
    pub(super) approve_stack: bool,
}

impl RecordingPrompter {
    pub(super) fn approving() -> Self {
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

pub(super) fn install_input_for_replan<'a>(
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
