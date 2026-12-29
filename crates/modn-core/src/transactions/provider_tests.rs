use super::catalog_tests::{plan, Fixture};
use super::undo::UndoRestore;
use super::{ManagedPackage, NativeInjectorPolicy, ProviderProvenance};
use crate::buckets::PackageSource;
use crate::history::{HistoryContext, HistoryRelease, StandalonePackage};
use crate::providers::{ProviderPackage, ProviderPackageVersion};
use anyhow::Result;

fn origin() -> ProviderProvenance {
    ProviderProvenance::new(
        "thunderstore",
        &ProviderPackage::new("denikson/BepInExPack_Valheim").expect("package"),
        &ProviderPackageVersion::new("5.4.2202").expect("version"),
    )
    .expect("origin")
}

fn context(fixture: &Fixture) -> HistoryContext {
    let source = PackageSource::Https {
        url: "https://fake.example/tool.zip".to_owned(),
    };
    HistoryContext::new("test-game", fixture.game.clone())
        .with_standalone(StandalonePackage::new("tool", source))
}

fn install(fixture: &mut Fixture, origin: &ProviderProvenance) -> Result<ManagedPackage> {
    let archive = fixture.archive("tool");
    let game = fixture.game.clone();
    let proposal = plan(&game, &archive);
    fixture
        .store
        .install_operations_zip_with_provider(&game, &archive, &proposal, origin, &[])
}

fn origin_of(release: Option<&HistoryRelease>) -> Option<&ProviderProvenance> {
    release.expect("release").provider.as_ref()
}

#[test]
fn an_install_stores_and_lists_its_provider_and_an_uninstall_removes_it() {
    let mut fixture = Fixture::new();
    let package = install(&mut fixture, &origin()).expect("install");
    assert_eq!(package.provider, Some(origin()));
    assert_eq!((package.nexus, package.catalog), (None, None));
    assert_eq!(
        fixture.store.provider_provenance(&package.id).expect("row"),
        Some(origin())
    );
    let listed = fixture.store.installed(&fixture.game).expect("installed");
    let value = serde_json::to_value(&listed[0]).expect("JSON");
    assert_eq!(
        value["provider"],
        serde_json::json!({
            "provider": "thunderstore",
            "package": "denikson/BepInExPack_Valheim",
            "version": "5.4.2202",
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
    let mut invalid = origin();
    invalid.package = "../escape".to_owned();
    assert!(install(&mut fixture, &invalid).is_err());

    fixture
        .store
        .connection
        .execute_batch(
            "CREATE TRIGGER fail_origin BEFORE INSERT ON provider_provenance
             BEGIN SELECT RAISE(ABORT, 'injected origin failure'); END;",
        )
        .expect("trigger");
    let error = install(&mut fixture, &origin()).expect_err("no origin, no install");
    assert!(
        error.to_string().contains("injected origin failure"),
        "{error:#}"
    );
    for table in ["managed_packages", "managed_files", "pending_transactions"] {
        assert_eq!(fixture.count(table), 0, "{table}");
    }
    assert!(!fixture.game.join("addons/tool.plugin").exists());
}

#[test]
fn undo_restores_the_provider_of_an_uninstalled_package() {
    let mut fixture = Fixture::new();
    fixture.store.set_history_context(context(&fixture));
    let package = install(&mut fixture, &origin()).expect("install");
    fixture.store.set_history_context(context(&fixture));
    fixture.uninstall(&package.id).expect("uninstall");

    let operations = fixture.store.history(None).expect("history");
    let installed = &operations[1].packages[0];
    assert_eq!(origin_of(installed.release_after.as_ref()), Some(&origin()));
    let target = operations[0].clone();
    let removed = &target.packages[0];
    assert_eq!(origin_of(removed.release_before.as_ref()), Some(&origin()));

    let archive = fixture.archive("tool");
    let game = fixture.game.clone();
    let restore = UndoRestore::new(
        archive.clone(),
        plan(&game, &archive),
        removed.files.clone(),
        None,
        Vec::new(),
        NativeInjectorPolicy::Refuse,
    )
    .with_provider(Some(origin()));
    fixture
        .store
        .set_history_context(context(&fixture).with_undo_of(target.id.clone()));
    let restored = fixture
        .store
        .restore_for_undo(&game, &target, &[restore])
        .expect("undo");
    assert_eq!(restored[0].provider, Some(origin()));
    assert_eq!(
        fixture.store.installed(&game).expect("installed")[0].provider,
        Some(origin())
    );
    let operations = fixture.store.history(None).expect("history");
    assert_eq!(
        origin_of(operations[0].packages[0].release_after.as_ref()),
        Some(&origin())
    );
}
