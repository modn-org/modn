use super::catalog_tests::{plan, reference, Fixture};
use super::install::Fault;
use super::provider_tests::{install_one, member, need, package, version, REFUSE};
use super::provider_update::Successor;
use super::{CatalogRelease, ManagedPackage, ProviderMember, ProviderNeed, ProviderProvenance};
use crate::error::{code_of, ErrorCode};
use crate::history::{HistoryFile, HistoryKind};
use anyhow::Result;

fn next(fixture: &Fixture, name: &str, to: &str, needs: Vec<ProviderNeed>) -> ProviderMember {
    let mut member = member(fixture, name, needs);
    member.archive = fixture.archive(&format!("{name}-{to}"));
    member.install.origin =
        ProviderProvenance::new("thunderstore", &package(name), &version(to)).expect("origin");
    member
}

fn update(
    fixture: &mut Fixture,
    old: &ManagedPackage,
    member: &ProviderMember,
    expected: Option<&[HistoryFile]>,
) -> Result<ManagedPackage> {
    let game = fixture.game.clone();
    let proposal = plan(&game, &member.archive);
    let store = &mut fixture.store;
    store.update_provider_package(&game, &old.id, member, REFUSE, expected, |_| Ok(proposal))
}

fn versions(fixture: &Fixture) -> Vec<String> {
    let installed = fixture.store.installed(&fixture.game).expect("installed");
    let origins = installed.into_iter().filter_map(|package| package.provider);
    let mut versions: Vec<String> = origins
        .map(|origin| format!("{} {}", origin.package, origin.version))
        .collect();
    versions.sort();
    versions
}

#[test]
fn an_update_is_one_record_with_both_versions_and_keeps_the_links() {
    let mut fixture = Fixture::new();
    let lib = install_one(&mut fixture, "lib", Vec::new());
    install_one(&mut fixture, "tool", vec![need("lib", "1.0.0")]);
    let newer = next(&fixture, "lib", "2.0.0", Vec::new());
    let updated = update(&mut fixture, &lib, &newer, None).expect("update");
    assert_eq!(versions(&fixture), ["team/lib 2.0.0", "team/tool 1.2.0"]);
    assert!(!fixture.game.join("addons/lib.plugin").exists());

    let operation = fixture.store.history(None).expect("history").remove(0);
    assert_eq!(operation.kind, HistoryKind::Update);
    let change = &operation.packages[0];
    let version = |release: &Option<crate::history::HistoryRelease>| {
        let origin = release.as_ref().expect("release").provider.as_ref();
        origin.expect("origin").version.clone()
    };
    assert_eq!(version(&change.release_before), "1.2.0");
    assert_eq!(version(&change.release_after), "2.0.0");
    let error = fixture.uninstall(&updated.id).expect_err("still needed");
    assert!(error.to_string().contains("(team/tool)"), "{error:#}");
}

#[test]
fn a_failed_update_keeps_the_old_version_and_its_origin() {
    let mut fixture = Fixture::new();
    let lib = install_one(&mut fixture, "lib", Vec::new());
    let newer = next(&fixture, "lib", "2.0.0", Vec::new());
    let game = fixture.game.clone();
    let error = fixture
        .store
        .update_locked(
            &game,
            &lib.id,
            &newer.archive,
            &plan(&game, &newer.archive),
            Successor::Provider(&newer.install),
            &[],
            REFUSE,
            Some(Fault::FailAfter(1)),
        )
        .expect_err("fault");
    assert!(format!("{error:#}").contains("rolled back"), "{error:#}");
    assert_eq!(versions(&fixture), ["team/lib 1.2.0"]);
    assert!(fixture.game.join("addons/lib.plugin").is_file());
    assert_eq!(fixture.count("pending_transactions"), 0);
}

#[test]
fn an_undo_refuses_other_bytes_than_the_record() {
    let mut fixture = Fixture::new();
    let lib = install_one(&mut fixture, "lib", Vec::new());
    let recorded = fixture.store.history(None).expect("history").remove(0);
    let newer = next(&fixture, "lib", "2.0.0", Vec::new());
    let mut files = recorded.packages[0].files.clone();
    for file in &mut files {
        file.digest_before = file.digest_after.clone();
    }
    let error = update(&mut fixture, &lib, &newer, Some(&files)).expect_err("other bytes");
    assert_eq!(code_of(&error), Some(ErrorCode::UndoFailed));
    assert_eq!(versions(&fixture), ["team/lib 1.2.0"]);
}

#[test]
fn an_online_dependent_refuses_a_lower_version_of_an_online_and_a_bucket_mod() {
    let mut fixture = Fixture::new();
    let lib = install_one(&mut fixture, "lib", Vec::new());
    let archive = fixture.archive("carried");
    let carried =
        CatalogRelease::new(reference("carried"), Vec::new()).with_version("1.5.0".to_owned());
    let bucket = fixture
        .install_release(&archive, carried)
        .expect("bucket mod");
    let mapped = ProviderNeed::new(
        &package("carried"),
        &version("1.4.0"),
        Some(reference("carried")),
    );
    install_one(&mut fixture, "tool", vec![need("lib", "1.1.0"), mapped]);

    let lower = next(&fixture, "lib", "1.0.0", Vec::new());
    let error = update(&mut fixture, &lib, &lower, None).expect_err("too old");
    assert_eq!(code_of(&error), Some(ErrorCode::PlanBlocked));
    assert_eq!(versions(&fixture), ["team/lib 1.2.0", "team/tool 1.2.0"]);

    let archive = fixture.archive("carried-old");
    let game = fixture.game.clone();
    for (to, accepted) in [("1.3.0", false), ("1.4.0", true)] {
        let release =
            CatalogRelease::new(reference("carried"), Vec::new()).with_version(to.to_owned());
        let proposal = plan(&game, &archive);
        let result = fixture.store.update_catalog_release(
            &game,
            &bucket.id,
            &archive,
            &proposal,
            &release,
            REFUSE,
            &[],
        );
        assert_eq!(result.is_ok(), accepted, "{to}: {result:?}");
        if let Err(error) = result {
            assert_eq!(code_of(&error), Some(ErrorCode::PlanBlocked));
        }
    }
}

#[test]
fn an_update_refuses_a_cycle_and_another_package() {
    let mut fixture = Fixture::new();
    let lib = install_one(&mut fixture, "lib", Vec::new());
    install_one(&mut fixture, "tool", vec![need("lib", "1.0.0")]);
    let circular = next(&fixture, "lib", "2.0.0", vec![need("tool", "1.0.0")]);
    let error = update(&mut fixture, &lib, &circular, None).expect_err("cycle");
    assert!(error.to_string().contains("dependency cycle"), "{error:#}");
    let foreign = next(&fixture, "other", "2.0.0", Vec::new());
    let error = update(&mut fixture, &lib, &foreign, None).expect_err("another package");
    assert!(
        error.to_string().contains("not installed from"),
        "{error:#}"
    );
    assert_eq!(versions(&fixture), ["team/lib 1.2.0", "team/tool 1.2.0"]);
}
