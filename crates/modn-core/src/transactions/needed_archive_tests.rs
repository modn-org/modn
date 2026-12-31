use super::catalog_tests::{reference, Fixture};
use super::history_tests::context;
use super::CatalogRelease;
use crate::buckets::PackageSource;
use crate::history::HistoryContext;

fn uninstalled(fixture: &mut Fixture, context: &HistoryContext) -> String {
    let archive = fixture.archive("mod");
    fixture.store.set_history_context(context.clone());
    let package = fixture
        .install_release(&archive, CatalogRelease::new(reference("mod"), Vec::new()))
        .expect("install");
    fixture.store.set_history_context(context.clone());
    fixture.uninstall(&package.id).expect("uninstall");
    let digest = &package.archive_blake3;
    digest.strip_prefix("blake3:").unwrap_or(digest).to_owned()
}

#[test]
fn an_undo_keeps_the_archive_that_modn_cannot_download_again() {
    let mut fixture = Fixture::new();
    let manual = context(&fixture, "mod", "mod.zip");
    let digest = uninstalled(&mut fixture, &manual);

    let needed = fixture.store.active_archive_digests().expect("digests");
    assert!(needed.contains(&digest), "{needed:?}");
}

#[test]
fn an_undo_can_download_a_public_archive_again() {
    let mut fixture = Fixture::new();
    let public = HistoryContext::new("test-game", fixture.game.clone()).with_source(
        &reference("mod"),
        PackageSource::Https {
            url: "https://fake.example/mod.zip".to_owned(),
        },
    );
    uninstalled(&mut fixture, &public);

    let needed = fixture.store.active_archive_digests().expect("digests");
    assert!(needed.is_empty(), "{needed:?}");
}

#[test]
fn a_pending_transaction_needs_its_archive() {
    let fixture = Fixture::new();
    let digest = "AB".repeat(32);
    fixture
        .store
        .connection
        .execute(
            "INSERT INTO pending_transactions
             (id, action, status, game_path, package_id, archive_blake3)
             VALUES ('tx', 'install', 'pending', '', 'mod', ?1)",
            [&digest],
        )
        .expect("pending transaction");

    let needed = fixture.store.active_archive_digests().expect("digests");
    assert!(needed.contains(&digest.to_ascii_lowercase()), "{needed:?}");
}
