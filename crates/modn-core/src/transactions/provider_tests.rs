use super::catalog_tests::{plan, reference, Fixture};
use super::undo::UndoRestore;
use super::{
    CatalogRelease, ManagedPackage, NativeInjectorPolicy, ProviderInstall, ProviderMember,
    ProviderNeed, ProviderNeedState, ProviderProvenance, UninstallScope,
};
use crate::error::{code_of, ErrorCode};
use crate::history::{HistoryContext, HistoryRelease};
use crate::providers::{ProviderPackage, ProviderPackageVersion};
use anyhow::Result;
use std::fs;

pub(super) const REFUSE: NativeInjectorPolicy = NativeInjectorPolicy::Refuse;

pub(super) fn package(name: &str) -> ProviderPackage {
    ProviderPackage::new(&format!("team/{name}")).expect("package")
}

pub(super) fn version(version: &str) -> ProviderPackageVersion {
    ProviderPackageVersion::new(version).expect("version")
}

fn origin(name: &str) -> ProviderProvenance {
    ProviderProvenance::new("thunderstore", &package(name), &version("1.2.0")).expect("origin")
}

pub(super) fn need(name: &str, lowest: &str) -> ProviderNeed {
    ProviderNeed::new(&package(name), &version(lowest), None)
}

pub(super) fn member(fixture: &Fixture, name: &str, needs: Vec<ProviderNeed>) -> ProviderMember {
    let url = format!("https://fake.example/{name}.zip");
    let install = ProviderInstall::new(origin(name), url, needs);
    ProviderMember::new(fixture.archive(name), install, Vec::new())
}

fn install(fixture: &mut Fixture, members: &[ProviderMember]) -> Result<Vec<ManagedPackage>> {
    let game = fixture.game.clone();
    fixture
        .store
        .set_history_context(HistoryContext::new("test-game", game.clone()));
    fixture
        .store
        .install_provider_stack(&game, members, REFUSE, |_, member| {
            Ok(plan(&game, &member.archive))
        })
}

pub(super) fn install_one(
    fixture: &mut Fixture,
    name: &str,
    needs: Vec<ProviderNeed>,
) -> ManagedPackage {
    let member = member(fixture, name, needs);
    install(fixture, &[member]).expect("install").remove(0)
}

fn state(fixture: &Fixture, need: &ProviderNeed) -> ProviderNeedState {
    fixture
        .store
        .provider_need_state(&fixture.game, "thunderstore", need)
        .expect("state")
}

fn origin_of(release: Option<&HistoryRelease>) -> Option<&ProviderProvenance> {
    release.expect("release").provider.as_ref()
}

#[test]
fn an_install_stores_and_lists_its_provider_and_an_uninstall_removes_it() {
    let mut fixture = Fixture::new();
    let package = install_one(&mut fixture, "tool", Vec::new());
    assert_eq!(package.provider, Some(origin("tool")));
    assert_eq!((package.nexus, package.catalog), (None, None));
    assert_eq!(
        fixture.store.provider_provenance(&package.id).expect("row"),
        Some(origin("tool"))
    );
    let listed = fixture.store.installed(&fixture.game).expect("installed");
    let value = serde_json::to_value(&listed[0]).expect("JSON");
    assert_eq!(
        value["provider"],
        serde_json::json!({
            "provider": "thunderstore",
            "package": "team/tool",
            "version": "1.2.0",
        })
    );

    fixture.uninstall(&package.id).expect("uninstall");
    assert_eq!(fixture.count("provider_provenance"), 0);
    assert_eq!(fixture.count("managed_packages"), 0);
}

#[test]
fn a_state_file_from_before_providers_has_no_origin() {
    let connection = rusqlite::Connection::open_in_memory().expect("database");
    let origin = super::provider::of_connection(&connection, "package").expect("no table");
    assert_eq!(origin, None);
}

#[test]
fn an_origin_that_cannot_be_stored_leaves_no_install() {
    let mut fixture = Fixture::new();
    let mut invalid = member(&fixture, "tool", Vec::new());
    invalid.install.origin.package = "../escape".to_owned();
    assert!(install(&mut fixture, &[invalid]).is_err());
    let mut invalid = member(&fixture, "tool", vec![need("lib", "1.0.0")]);
    invalid.install.needs[0].package = "../escape".to_owned();
    let error = install(&mut fixture, &[invalid]).expect_err("invalid need");
    assert!(
        format!("{error:#}").contains("invalid provider requirement"),
        "{error:#}"
    );

    fixture
        .store
        .connection
        .execute_batch(
            "CREATE TRIGGER fail_origin BEFORE INSERT ON provider_provenance
             BEGIN SELECT RAISE(ABORT, 'injected origin failure'); END;",
        )
        .expect("trigger");
    let failing = member(&fixture, "tool", Vec::new());
    let error = install(&mut fixture, &[failing]).expect_err("no origin, no install");
    assert!(
        format!("{error:#}").contains("injected origin failure"),
        "{error:#}"
    );
    for table in ["managed_packages", "managed_files", "pending_transactions"] {
        assert_eq!(fixture.count(table), 0, "{table}");
    }
    assert!(!fixture.game.join("addons/tool.plugin").exists());
}

#[test]
fn a_stack_is_one_operation_whose_needs_block_an_uninstall() {
    let mut fixture = Fixture::new();
    let members = [
        member(&fixture, "lib", Vec::new()),
        member(&fixture, "tool", vec![need("lib", "1.0.0")]),
    ];
    let installed = install(&mut fixture, &members).expect("install");
    let operations = fixture.store.history(None).expect("history");
    assert_eq!(operations.len(), 1);
    assert_eq!(operations[0].packages.len(), 2);

    let error = fixture.uninstall(&installed[0].id).expect_err("needed");
    assert!(error.to_string().contains("(team/tool)"), "{error:#}");
    assert!(fixture.game.join("addons/lib.plugin").is_file());

    let scope = UninstallScope::default().including_dependents(true);
    let removed = fixture
        .store
        .plan_uninstall(&fixture.game, "team/lib", scope)
        .expect("plan by package name");
    assert_eq!(removed.len(), 2);
    fixture.uninstall(&installed[1].id).expect("dependent");
    fixture.uninstall(&installed[0].id).expect("free again");
}

#[test]
fn a_failed_member_leaves_no_part_of_the_stack() {
    let mut fixture = Fixture::new();
    let members = [
        member(&fixture, "lib", Vec::new()),
        member(&fixture, "tool", vec![need("other", "1.0.0")]),
    ];
    let error = install(&mut fixture, &members).expect_err("a missing need");
    assert_eq!(code_of(&error), Some(ErrorCode::DependencyMissing));
    assert!(
        format!("{error:#}").contains("team/tool needs team/other 1.0.0"),
        "{error:#}"
    );
    assert_eq!(fixture.count("managed_packages"), 0);
    assert!(!fixture.game.join("addons/lib.plugin").exists());
}

#[test]
fn a_need_wants_an_intact_package_that_is_new_enough() {
    let mut fixture = Fixture::new();
    assert_eq!(
        state(&fixture, &need("lib", "1.0.0")),
        ProviderNeedState::Missing
    );
    let lib = install_one(&mut fixture, "lib", Vec::new());
    for (lowest, expected) in [
        ("1.2.0", ProviderNeedState::Ready(lib.id.clone())),
        (
            "1.10.0",
            ProviderNeedState::Older {
                version: "1.2.0".to_owned(),
                catalog: None,
            },
        ),
    ] {
        assert_eq!(state(&fixture, &need("lib", lowest)), expected, "{lowest}");
    }
    fs::write(fixture.game.join("addons/lib.plugin"), "edited").expect("edit");
    assert_eq!(
        state(&fixture, &need("lib", "1.0.0")),
        ProviderNeedState::Damaged(lib.id)
    );
    let tool = member(&fixture, "tool", vec![need("lib", "1.0.0")]);
    let error = install(&mut fixture, &[tool]).expect_err("a damaged need");
    assert_eq!(code_of(&error), Some(ErrorCode::DependencyMissing));
}

#[test]
fn the_bucket_mod_that_carries_a_package_satisfies_the_need() {
    let mut fixture = Fixture::new();
    let archive = fixture.archive("carried");
    let release = CatalogRelease::new(reference("carried"), Vec::new());
    let carried = fixture.install_release(&archive, release).expect("bucket");
    assert_eq!(
        state(&fixture, &need("lib", "1.0.0")),
        ProviderNeedState::Missing
    );
    let mapped = ProviderNeed::new(
        &package("lib"),
        &version("1.0.0"),
        Some(reference("carried")),
    );
    assert_eq!(
        state(&fixture, &mapped),
        ProviderNeedState::Ready(carried.id.clone())
    );
    install_one(&mut fixture, "tool", vec![mapped]);
    let error = fixture.uninstall(&carried.id).expect_err("needed");
    assert!(error.to_string().contains("(team/tool)"), "{error:#}");
}

#[test]
fn a_package_installs_once_per_game() {
    let mut fixture = Fixture::new();
    install_one(&mut fixture, "tool", Vec::new());
    let again = member(&fixture, "tool", Vec::new());
    let error = install(&mut fixture, &[again]).expect_err("installed");
    assert_eq!(code_of(&error), Some(ErrorCode::AlreadyInstalled));
    assert_eq!(fixture.count("managed_packages"), 1);
}

#[test]
fn a_native_library_needs_the_approval_of_the_user() {
    let mut fixture = Fixture::new();
    let mut native = member(&fixture, "tool", Vec::new());
    native.install = native.install.with_native_injector(true);
    let error = install(&mut fixture, &[native.clone()]).expect_err("no approval");
    assert_eq!(code_of(&error), Some(ErrorCode::NativeInjectorNotAllowed));
    assert_eq!(fixture.count("managed_packages"), 0);

    let game = fixture.game.clone();
    let allow = NativeInjectorPolicy::Allow;
    fixture
        .store
        .install_provider_stack(&game, &[native], allow, |_, member| {
            Ok(plan(&game, &member.archive))
        })
        .expect("approved");
}

#[test]
fn the_first_archive_of_a_version_is_its_pin() {
    let mut fixture = Fixture::new();
    let pin = |fixture: &Fixture, name: &str| {
        fixture
            .store
            .provider_archive_pin(&origin(name))
            .expect("pin")
    };
    assert_eq!(pin(&fixture, "tool"), None);
    let bytes = fs::read(fixture.archive("tool")).expect("archive");
    let expected = Some(blake3::hash(&bytes).to_hex().to_string());
    let package = install_one(&mut fixture, "tool", Vec::new());
    assert_eq!(pin(&fixture, "tool"), expected);
    assert_eq!(pin(&fixture, "other"), None);
    fixture.uninstall(&package.id).expect("uninstall");
    assert_eq!(
        pin(&fixture, "tool"),
        expected,
        "an uninstall keeps the pin"
    );

    let mut other = member(&fixture, "tool", Vec::new());
    other.archive = fixture.archive("other-bytes");
    fixture.game = fixture.game.parent().expect("folder").join("second");
    fs::create_dir_all(&fixture.game).expect("second game");
    fixture.game = fixture.game.canonicalize().expect("second game");
    install(&mut fixture, &[other]).expect("install elsewhere");
    assert_eq!(
        pin(&fixture, "tool"),
        expected,
        "the first record counts, for every game"
    );
}

#[test]
fn undo_restores_the_provider_and_the_needs_of_an_uninstalled_package() {
    let mut fixture = Fixture::new();
    let lib = install_one(&mut fixture, "lib", Vec::new());
    let package = install_one(&mut fixture, "tool", vec![need("lib", "1.0.0")]);
    fixture.uninstall(&package.id).expect("uninstall");

    let operations = fixture.store.history(None).expect("history");
    let target = operations[0].clone();
    let removed = &target.packages[0];
    let release = removed.release_before.as_ref().expect("release");
    assert_eq!(origin_of(Some(release)), Some(&origin("tool")));
    let provided = ProviderInstall::of_release(release).expect("a provider release");
    assert_eq!(provided.needs, [need("lib", "1.0.0")]);

    let archive = fixture.archive("tool");
    let game = fixture.game.clone();
    let restore = UndoRestore::new(
        archive.clone(),
        plan(&game, &archive),
        removed.files.clone(),
        None,
        Vec::new(),
        REFUSE,
    )
    .with_provider(Some(provided));
    let context = HistoryContext::new("test-game", game.clone());
    fixture
        .store
        .set_history_context(context.with_undo_of(target.id.clone()));
    let restored = fixture
        .store
        .restore_for_undo(&game, &target, &[restore])
        .expect("undo");
    assert_eq!(restored[0].provider, Some(origin("tool")));
    let operations = fixture.store.history(None).expect("history");
    assert_eq!(
        origin_of(operations[0].packages[0].release_after.as_ref()),
        Some(&origin("tool"))
    );
    fixture.uninstall(&lib.id).expect_err("the need is back");
}
