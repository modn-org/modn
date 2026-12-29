use super::catalog_tests::{plan, reference, Fixture};
use super::{CatalogRelease, NativeInjectorPolicy};
use crate::error::{code_of, ErrorCode};
use crate::history::{HistoryContext, HistoryFile, HistoryOperation};
use crate::transactions::undo::UndoRestore;

struct Removed {
    fixture: Fixture,
    target: HistoryOperation,
    restore: UndoRestore,
}

fn removed(recorded: impl Fn(&HistoryOperation) -> Vec<HistoryFile>) -> Removed {
    let mut fixture = Fixture::new();
    let archive = fixture.archive("example");
    let context = HistoryContext::new("test-game", fixture.game.clone());
    let release = CatalogRelease::new(reference("example"), Vec::new());
    fixture.store.set_history_context(context.clone());
    let package = fixture
        .install_release(&archive, release.clone())
        .expect("install");
    fixture.store.set_history_context(context.clone());
    fixture.uninstall(&package.id).expect("uninstall");
    let target = fixture.store.history(None).expect("history")[0].clone();
    let restore = UndoRestore::new(
        archive.clone(),
        plan(&fixture.game, &archive),
        recorded(&target),
        Some(release),
        Vec::new(),
        NativeInjectorPolicy::Refuse,
    );
    fixture
        .store
        .set_history_context(context.with_undo_of(target.id.clone()));
    Removed {
        fixture,
        target,
        restore,
    }
}

fn restore(removed: &mut Removed) -> anyhow::Error {
    let game = removed.fixture.game.clone();
    removed
        .fixture
        .store
        .restore_for_undo(
            &game,
            &removed.target,
            std::slice::from_ref(&removed.restore),
        )
        .expect_err("undo must fail")
}

#[test]
fn an_undo_that_cannot_finalize_names_recover_and_recover_removes_its_packages() {
    let mut removed = removed(|target| target.packages[0].files.clone());
    removed
        .fixture
        .store
        .connection
        .execute_batch(
            "CREATE TEMP TRIGGER refuse_finalize BEFORE DELETE ON main.pending_stacks
             BEGIN SELECT RAISE(ABORT, 'injected finalize failure'); END;",
        )
        .expect("trigger");

    let error = format!("{:#}", restore(&mut removed));
    assert!(error.contains("injected finalize failure"), "{error}");
    assert!(
        error.contains("'modn recover' rolls back all restored packages"),
        "{error}"
    );

    let fixture = &mut removed.fixture;
    assert_eq!(fixture.count("pending_stacks"), 1);
    fixture
        .store
        .connection
        .execute_batch("DROP TRIGGER temp.refuse_finalize")
        .expect("drop trigger");
    fixture.store.recover().expect("recover");
    assert_eq!(fixture.pending_stack_rows(), 0);
    assert_eq!(fixture.count("managed_packages"), 0);
}

#[test]
fn an_undo_whose_restored_digests_differ_rolls_back_its_packages() {
    let mut removed = removed(|_| Vec::new());

    let error = restore(&mut removed);
    assert_eq!(code_of(&error), Some(ErrorCode::UndoFailed), "{error:#}");
    let error = format!("{error:#}");
    assert!(
        error.contains("do not match the recorded digests"),
        "{error}"
    );
    assert!(
        error.contains("undo rolled back 1 restored package(s)"),
        "{error}"
    );
    assert_eq!(removed.fixture.pending_stack_rows(), 0);
    assert_eq!(removed.fixture.count("managed_packages"), 0);
}
