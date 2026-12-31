use super::commit_support::{digest, manifest, CommitFixture, GAME};
use super::fixtures::{install_plan, tree};
use super::update_support::{install, plan, release, update_facts};
use crate::catalog_pipeline::DependentRequirement;
use crate::error::{code_of, ErrorCode};
use crate::history::HistoryContext;
use crate::progress::OperationControl;
use crate::provider_pipeline::ProviderInstaller;
use crate::providers::tests::fake::{Answer, Fake, FakeTransport, PACKAGE, RELEASE};
use crate::providers::{ProviderClient, ProviderPackage, ProviderPackageVersion};
use crate::state::Store;
use crate::transactions::{
    NativeInjectorPolicy, ProviderInstall, ProviderMember, ProviderNeed, ProviderProvenance,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

const LIBRARY: &str = "https://fake.example/api/valheim/team/lib/1.0.0";
const DOWNLOADS: [(&str, &str); 2] = [
    ("tool", "https://cdn.fake.example/p/team/tool/1.2.0.zip"),
    ("lib", "https://cdn.fake.example/p/team/lib/1.0.0.zip"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    Install,
    Update,
}

fn member(archive: PathBuf, name: &str, version: &str, needs: Vec<ProviderNeed>) -> ProviderMember {
    let package = ProviderPackage::new(&format!("team/{name}")).expect("package");
    let version = ProviderPackageVersion::new(version).expect("version");
    let origin = ProviderProvenance::new("fake", &package, &version).expect("origin");
    let url = format!("https://cdn.fake.example/{name}.zip");
    ProviderMember::new(
        archive,
        ProviderInstall::new(origin, url, needs),
        Vec::new(),
    )
}

fn change_after_review(change: Change, before: &str, after: &str) {
    let fixture = CommitFixture::new();
    let page = |name: &str, version: &str, needs: &[(&str, &str)]| {
        let package = format!("team/{name}");
        let page = serde_json::json!({
            "package": package, "name": name, "version": version, "needs": needs,
        });
        Answer::Body(page.to_string().into_bytes())
    };
    let tool = page("tool", "1.2.0", &[("team/lib", "1.0.0")]);
    let network = FakeTransport::new(&[
        (PACKAGE, tool.clone()),
        (RELEASE, tool),
        (LIBRARY, page("lib", "1.0.0", &[])),
    ]);
    for (name, url) in DOWNLOADS {
        let archive = fs::read(fixture.plugin_zip(name)).expect("archive");
        network.set(url, Answer::Body(archive));
    }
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
    store.set_history_context(HistoryContext::new(GAME, fixture.game()));
    if change == Change::Update {
        let old = ["lib", "tool"].map(|name| {
            let archive = fixture.versioned_plugin(&format!("{name}-old.zip"), name, "old");
            member(archive, name, "0.9.0", Vec::new())
        });
        let plan =
            |_: &Store, member: &ProviderMember| Ok(install_plan(fixture.game(), &member.archive));
        store
            .install_provider_stack(fixture.game(), &old, NativeInjectorPolicy::Refuse, plan)
            .expect("old versions");
    }
    let installed = fixture.count("managed_packages");
    let packages = match change {
        Change::Install => installer.resolve(Some(&store), &package, None),
        Change::Update => installer.resolve_update(&store, &package, None),
    }
    .expect("packages");
    assert_eq!(packages.len(), 2);
    let review = installer
        .review(Some(&store), &fixture.cache(), packages, &[])
        .expect("review");

    let policy = fixture.module().join("main.lua");
    let reviewed = fs::read_to_string(&policy).expect("module");
    let changed = reviewed.replace(before, after);
    assert_ne!(changed, reviewed);
    fs::write(&policy, changed).expect("changed module");
    let untouched = tree(fixture.game());
    let install = |store: &mut _| {
        let refuse = NativeInjectorPolicy::Refuse;
        match change {
            Change::Install => installer
                .install(store, &review, &[], refuse)
                .map(|packages| packages.len()),
            Change::Update => installer
                .update(store, &review, &[], refuse)
                .map(|changes| changes.len()),
        }
    };

    let error = install(&mut store).expect_err("a changed plan");
    assert_eq!(code_of(&error), Some(ErrorCode::PlanStale), "{error:#}");
    assert_eq!(tree(fixture.game()), untouched);
    assert_eq!(fixture.count("managed_packages"), installed);

    fs::write(&policy, reviewed).expect("reviewed module");
    assert_eq!(install(&mut store).expect("install"), 2);
}

#[test]
fn a_plan_that_changes_after_the_review_installs_nothing() {
    change_after_review(Change::Install, "\"addons/\"", "\"stale/\"");
}

#[test]
fn an_update_checks_the_plan_of_every_package_before_the_first_change() {
    let other_tool = r#"(suffix == "tool.plugin" and "moved/" or "addons/")"#;
    change_after_review(Change::Update, "\"addons/\"", other_tool);
}

#[test]
fn a_plan_that_an_earlier_package_changes_installs_nothing() {
    let depends_on_library = r#"(metadata("addons/lib.plugin") and "moved/" or "addons/")"#;
    change_after_review(Change::Install, "\"addons/\"", depends_on_library);
}

#[test]
fn an_update_must_satisfy_every_need_of_an_online_mod() {
    let fixture = CommitFixture::new();
    let old = fixture.versioned_plugin("base-1.zip", "base", "v1");
    let new = fixture.versioned_plugin("base-2.zip", "base", "v2");
    fixture.add(&manifest("base", Some(&digest(&old))));
    let mut store = fixture.open_store();
    store.set_history_context(HistoryContext::new(GAME, fixture.game()));
    let base = release("base", "4.0", Vec::new());
    let carrier = base.reference.clone();
    install(&fixture, &mut store, &old, "base", base);
    let package = |name: &str| ProviderPackage::new(name).expect("package");
    let version = |text: &str| ProviderPackageVersion::new(text).expect("version");
    let needs = [("team/a", "1.0.0"), ("team/b", "3.0.0")]
        .map(|(name, lowest)| {
            ProviderNeed::new(&package(name), &version(lowest), Some(carrier.clone()))
        })
        .to_vec();
    let origin =
        ProviderProvenance::new("fake", &package("team/top"), &version("1.0.0")).expect("origin");
    let url = "https://cdn.fake.example/top.zip".to_owned();
    let top = ProviderMember::new(
        fixture.plugin_zip("top"),
        ProviderInstall::new(origin, url, needs),
        Vec::new(),
    );
    store
        .install_provider_stack(
            fixture.game(),
            &[top],
            NativeInjectorPolicy::Refuse,
            |_, member| Ok(install_plan(fixture.game(), &member.archive)),
        )
        .expect("online mod");

    for (target, requirement, satisfied) in [
        (
            "2.0",
            DependentRequirement::Requires(">=3.0.0".into()),
            false,
        ),
        (
            "3.0",
            DependentRequirement::Requires(">=1.0.0".into()),
            true,
        ),
        ("next", DependentRequirement::Unrestricted, true),
    ] {
        let mut published = manifest("base", Some(&digest(&new)));
        published.version = target.to_owned();
        fixture.add(&published);
        let plan = plan(&fixture, &store, "base", std::slice::from_ref(&new));
        let dependent = &update_facts(&plan).dependents[0];
        assert_eq!(dependent.package, "team/top");
        assert_eq!(dependent.requirement, requirement, "{target}");
        assert_eq!(dependent.satisfied, satisfied, "{target}");
    }
}
