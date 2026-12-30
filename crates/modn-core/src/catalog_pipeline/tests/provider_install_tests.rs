use super::commit_support::{CommitFixture, GAME};
use super::fixtures::tree;
use crate::buckets::PackageSource;
use crate::error::{code_of, ErrorCode};
use crate::history::{HistoryContext, StandalonePackage};
use crate::progress::OperationControl;
use crate::provider_pipeline::ProviderInstaller;
use crate::providers::tests::fake::{Answer, Fake, FakeTransport, PACKAGE, RELEASE};
use crate::providers::{ProviderClient, ProviderPackage};
use crate::transactions::NativeInjectorPolicy;
use std::collections::BTreeMap;
use std::fs;

const DOWNLOAD: &str = "https://cdn.fake.example/p/team/tool/1.2.0.zip";

#[test]
fn a_plan_that_changes_after_the_review_installs_nothing() {
    let fixture = CommitFixture::new();
    let page = serde_json::json!({"package": "team/tool", "name": "Tool", "version": "1.2.0"});
    let page = Answer::Body(page.to_string().into_bytes());
    let archive = fs::read(fixture.plugin_zip("tool")).expect("archive");
    let network = FakeTransport::new(&[
        (PACKAGE, page.clone()),
        (RELEASE, page),
        (DOWNLOAD, Answer::Body(archive)),
    ]);
    let answers = tempfile::tempdir().expect("answers");
    let control = OperationControl::default();
    let client = ProviderClient::new(&Fake, &network, &control, answers.path());
    let installer = ProviderInstaller {
        roots: fixture.roots(),
        game_id: GAME,
        installation: fixture.game(),
        community: "valheim",
        client: &client,
        carried: BTreeMap::new(),
    };
    let package = ProviderPackage::new("team/tool").expect("package");
    let mut store = fixture.open_store();
    store.set_history_context(HistoryContext::new(GAME, fixture.game()).with_standalone(
        StandalonePackage::new(
            "tool",
            PackageSource::Https {
                url: DOWNLOAD.to_owned(),
            },
        ),
    ));
    let packages = installer
        .resolve(Some(&store), &package, None)
        .expect("packages");
    let review = installer
        .review(Some(&store), &fixture.cache(), packages, &[])
        .expect("review");

    let policy = fixture.module().join("main.lua");
    let reviewed = fs::read_to_string(&policy).expect("module");
    let changed = reviewed.replace("\"addons/\"", "\"stale/\"");
    assert_ne!(changed, reviewed);
    fs::write(&policy, changed).expect("changed module");
    let before = tree(fixture.game());
    let install =
        |store: &mut _| installer.install(store, &review, &[], NativeInjectorPolicy::Refuse);

    let error = install(&mut store).expect_err("a changed plan");
    assert_eq!(code_of(&error), Some(ErrorCode::PlanStale), "{error:#}");
    assert_eq!(tree(fixture.game()), before);
    assert_eq!(fixture.count("managed_packages"), 0);

    fs::write(&policy, reviewed).expect("reviewed module");
    assert_eq!(install(&mut store).expect("install").len(), 1);
}
