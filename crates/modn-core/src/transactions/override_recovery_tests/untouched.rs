use super::*;

const EDIT: &[u8] = b"user-edit";

fn override_fixture() -> (Fixture, ManagedPackage, PathBuf) {
    let mut fixture = Fixture::new();
    let first_archive = fixture.archive("first", &[("pack/one.bin", OLD)]);
    let first = fixture.install(&first_archive, &[("pack/one.bin", ONE)]);
    let second_archive = fixture.archive("second", &[("pack/one.bin", NEW)]);
    (fixture, first, second_archive)
}

impl Fixture {
    fn stop_after_backup(&mut self, archive: &Path) -> String {
        let id = self.crash(archive, &[("pack/one.bin", ONE)]);
        let (temp, backup) = self.witness(&id, ONE, 0);
        fs::remove_file(self.dest(ONE)).expect("undo placement");
        fs::hard_link(&backup, self.dest(ONE)).expect("old file still in place");
        fs::remove_file(temp).expect("undo staging");
        self.store
            .connection
            .execute("DELETE FROM pending_links WHERE transaction_id=?1", [&id])
            .expect("undo link record");
        id
    }

    fn assert_no_transaction_files(&self) {
        let left: Vec<_> = fs::read_dir(self.game.join("addons"))
            .expect("addons")
            .map(|entry| entry.expect("entry").file_name())
            .filter(|name| name.to_string_lossy().starts_with(".modn-txn-"))
            .collect();
        assert!(left.is_empty(), "left in the game folder: {left:?}");
    }

    fn assert_edit_kept(&mut self, first: &ManagedPackage) {
        assert_eq!(self.store.recover().expect("recover"), 1);
        assert_eq!(fs::read(self.dest(ONE)).expect("bytes"), EDIT);
        self.assert_old_winner(ONE, first, 1);
        self.assert_no_transaction_files();
        assert!(self.store.pending().expect("pending").is_empty());
    }
}

#[test]
fn an_override_that_cannot_record_the_replaced_file_leaves_no_backup() {
    let (mut fixture, first, second_archive) = override_fixture();
    fixture
        .store
        .connection
        .execute_batch(
            "CREATE TEMP TRIGGER refuse_override BEFORE INSERT ON main.pending_overrides
             BEGIN SELECT RAISE(ABORT, 'injected failure'); END;",
        )
        .expect("trigger");
    let plan = fixture.plan(&second_archive, &[("pack/one.bin", ONE)]);
    let game = fixture.game.clone();
    let error = fixture
        .store
        .install_operations_zip_with_permissions(&game, &second_archive, &plan, &[])
        .expect_err("stopped before the record");
    assert!(
        format!("{error:#}").contains("injected failure"),
        "{error:#}"
    );
    fixture.assert_old_owner(ONE, &first, 1);
    fixture.assert_no_transaction_files();
}

#[test]
fn override_recovery_after_backup_removes_the_backup() {
    let (mut fixture, first, second_archive) = override_fixture();
    fixture.stop_after_backup(&second_archive);
    assert_eq!(fixture.store.recover().expect("recover"), 1);
    fixture.assert_old_owner(ONE, &first, 1);
    fixture.assert_no_transaction_files();
}

#[test]
fn override_recovery_keeps_an_edit_made_before_the_backup() {
    let (mut fixture, first, second_archive) = override_fixture();
    let id = fixture.stop_after_backup(&second_archive);
    fs::remove_file(fixture.witness(&id, ONE, 0).1).expect("no backup yet");
    fs::write(fixture.dest(ONE), EDIT).expect("edit");
    fixture.assert_edit_kept(&first);
}

#[test]
fn override_recovery_keeps_an_edit_made_through_the_backup_link() {
    let (mut fixture, first, second_archive) = override_fixture();
    let id = fixture.stop_after_backup(&second_archive);
    fs::write(fixture.dest(ONE), EDIT).expect("edit");
    let backup = fixture.witness(&id, ONE, 0).1;
    assert_eq!(fs::read(backup).expect("shared bytes"), EDIT);
    fixture.assert_edit_kept(&first);
}

#[test]
fn override_recovery_refuses_a_file_that_is_not_the_backup() {
    let (mut fixture, _first, second_archive) = override_fixture();
    let id = fixture.stop_after_backup(&second_archive);
    fs::remove_file(fixture.dest(ONE)).expect("replace");
    fs::write(fixture.dest(ONE), EDIT).expect("other file");
    let error = fixture.store.recover().expect_err("refuse");
    assert!(format!("{error:#}").contains("CONFLICT"), "{error:#}");
    assert_eq!(fs::read(fixture.dest(ONE)).expect("bytes"), EDIT);
    let backup = fixture.witness(&id, ONE, 0).1;
    assert_eq!(fs::read(backup).expect("backup kept"), OLD);
    assert_eq!(fixture.store.pending().expect("pending").len(), 1);
}

#[test]
fn override_recovery_refuses_an_edit_when_the_journal_does_not_record_links() {
    let (mut fixture, _first, second_archive) = override_fixture();
    let id = fixture.stop_after_backup(&second_archive);
    fixture
        .store
        .connection
        .execute(
            "DELETE FROM link_recorded_journals WHERE transaction_id=?1",
            [&id],
        )
        .expect("journal of an earlier version");
    fs::write(fixture.dest(ONE), EDIT).expect("edit");
    let error = fixture.store.recover().expect_err("refuse");
    assert!(format!("{error:#}").contains("CONFLICT"), "{error:#}");
    assert_eq!(fs::read(fixture.dest(ONE)).expect("bytes"), EDIT);
    assert!(fixture.witness(&id, ONE, 0).1.exists(), "backup kept");
    assert_eq!(fixture.store.pending().expect("pending").len(), 1);
}
