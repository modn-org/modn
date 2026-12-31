use super::catalog_tests::{module_source, plan_into, Fixture};
use super::ManagedPackage;
use crate::history::HistoryContext;
use std::fs;
use std::path::Path;

impl Fixture {
    fn install_into(&mut self, archive: &Path, directory: &str) -> anyhow::Result<ManagedPackage> {
        let proposal = plan_into(&self.game, archive, directory);
        let game = self.game.clone();
        {
            self.store.install_operations_zip(&game, archive, &proposal)
        }
    }

    fn interrupted_into(&mut self, archive: &Path, directory: &str) -> anyhow::Error {
        let proposal = plan_into(&self.game, archive, directory);
        let game = self.game.clone();
        {
            self.store
                .install_operations_inner(&game, archive, &proposal, Some(1))
        }
        .unwrap_err()
    }

    #[cfg(target_os = "linux")]
    fn rename_as_an_earlier_release_recorded(&self, from: &str, to: &str) {
        fs::rename(self.game.join(from), self.game.join(to)).unwrap();
        for table in ["managed_files", "file_claims", "created_directories"] {
            let changed = self
                .store
                .connection
                .execute(
                    &format!(
                        "UPDATE {table} SET relative_path=replace(relative_path, ?1, ?2),
                         path_key=replace(path_key, ?1, ?2) WHERE instr(relative_path, ?1)=1"
                    ),
                    [from, to],
                )
                .unwrap();
            assert_eq!(changed, 1, "{table}");
        }
    }

    fn recover(&mut self) {
        self.store.recover().unwrap();
    }
}

#[test]
fn uninstall_removes_the_directories_its_install_created() {
    let mut fixture = Fixture::new();
    let archive = fixture.archive("deep");
    let package = fixture.install_into(&archive, "mods/nested/deep").unwrap();
    assert!(fixture.game.join("mods/nested/deep/deep.plugin").is_file());
    assert_eq!(fixture.count("created_directories"), 3);
    assert_eq!(fixture.count("pending_created_directories"), 0);

    fixture.uninstall(&package.id).unwrap();
    assert!(!fixture.game.join("mods").exists());
    assert!(fixture.game.join("bin/TestGame.exe").is_file());
    assert_eq!(fixture.count("created_directories"), 0);
}

#[test]
fn the_undo_of_an_install_removes_its_directories_and_keeps_user_content() {
    let mut fixture = Fixture::new();
    for user_file in [None, Some("mods/user.txt")] {
        let archive = fixture.archive("deep");
        let context = HistoryContext::new("test-game", fixture.game.clone());
        fixture.store.set_history_context(context);
        fixture.install_into(&archive, "mods/nested/deep").unwrap();
        if let Some(file) = user_file {
            fs::write(fixture.game.join(file), b"user").unwrap();
        }
        let game = fixture.game.clone();
        let target = fixture.store.history(None).unwrap().remove(0);
        fixture.store.uninstall_for_undo(&game, &target).unwrap();
        assert!(!fixture.game.join("mods/nested").exists());
        assert_eq!(fixture.game.join("mods").exists(), user_file.is_some());
    }
    assert_eq!(
        fs::read(fixture.game.join("mods/user.txt")).unwrap(),
        b"user"
    );
}

#[cfg(windows)]
#[test]
fn a_directory_in_use_stays_recorded_and_does_not_fail_the_undo() {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 1;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    let mut fixture = Fixture::new();
    let archive = fixture.archive("deep");
    let context = HistoryContext::new("test-game", fixture.game.clone());
    fixture.store.set_history_context(context);
    fixture.install_into(&archive, "mods/nested/deep").unwrap();
    let in_use = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(fixture.game.join("mods/nested"))
        .unwrap();
    let game = fixture.game.clone();
    let target = fixture.store.history(None).unwrap().remove(0);
    fixture.store.uninstall_for_undo(&game, &target).unwrap();
    assert!(fixture.game.join("mods/nested").is_dir());
    assert!(fixture.count("created_directories") > 0);
    drop(in_use);
    fixture.store.recover().unwrap();
    assert!(!fixture.game.join("mods").exists());
}

#[test]
fn a_directory_that_existed_before_modn_is_never_removed() {
    let mut fixture = Fixture::new();
    fs::create_dir_all(fixture.game.join("mods")).unwrap();
    let archive = fixture.archive("inner");
    let package = fixture.install_into(&archive, "mods/inner").unwrap();
    assert_eq!(fixture.count("created_directories"), 1);
    fixture.uninstall(&package.id).unwrap();
    assert!(!fixture.game.join("mods/inner").exists());
    assert!(fixture.game.join("mods").is_dir());
}

#[test]
fn a_shared_directory_stays_until_its_last_file_is_gone() {
    let mut fixture = Fixture::new();
    let first = fixture.archive("first");
    let second = fixture.archive("second");
    let a = fixture.install_into(&first, "mods/shared").unwrap();
    let b = fixture.install_into(&second, "mods/shared").unwrap();
    assert_eq!(fixture.count("created_directories"), 2);

    fixture.uninstall(&a.id).unwrap();
    assert!(fixture.game.join("mods/shared/second.plugin").is_file());
    assert_eq!(fixture.count("created_directories"), 2);
    fixture.uninstall(&b.id).unwrap();
    assert!(!fixture.game.join("mods").exists());
    assert_eq!(fixture.count("created_directories"), 0);
}

#[test]
fn user_content_keeps_a_directory_until_recovery_finds_it_empty() {
    let mut fixture = Fixture::new();
    let archive = fixture.archive("owned");
    let package = fixture.install_into(&archive, "mods").unwrap();
    let user_file = fixture.game.join("mods/user.txt");
    fs::write(&user_file, b"user").unwrap();

    fixture.uninstall(&package.id).unwrap();
    assert_eq!(fs::read(&user_file).unwrap(), b"user");
    assert_eq!(fixture.count("created_directories"), 1);

    fs::remove_file(&user_file).unwrap();
    fixture.recover();
    assert!(!fixture.game.join("mods").exists());
    assert_eq!(fixture.count("created_directories"), 0);
}

#[test]
fn unregistering_a_game_ends_its_directory_records() {
    let mut fixture = Fixture::new();
    let archive = fixture.archive("owned");
    let package = fixture.install_into(&archive, "mods").unwrap();
    let user_file = fixture.game.join("mods/user.txt");
    fs::write(&user_file, b"user").unwrap();
    fixture.uninstall(&package.id).unwrap();
    assert_eq!(fixture.count("created_directories"), 1);

    let game = fixture.game.clone();
    let data = tempfile::tempdir().unwrap();
    let roots = crate::manager_roots::ManagerRoots::new(data.path(), None)
        .with_development_modules(Some(module_source()));
    { fixture.store.add_game(&roots, "test-game", &game, "manual") }.unwrap();
    fixture.store.remove_game("test-game", Some(&game)).unwrap();
    assert_eq!(fixture.count("created_directories"), 0);
    assert_eq!(fs::read(&user_file).unwrap(), b"user");
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn a_replaced_directory_is_forgotten_but_never_removed() {
    let mut fixture = Fixture::new();
    let archive = fixture.archive("owned");
    let package = fixture.install_into(&archive, "mods").unwrap();
    let file = fixture.game.join("mods/owned.plugin");
    let bytes = fs::read(&file).unwrap();
    fs::remove_dir_all(fixture.game.join("mods")).unwrap();
    fs::create_dir(fixture.game.join("mods")).unwrap();
    fs::write(&file, bytes).unwrap();

    fixture.uninstall(&package.id).unwrap();
    assert!(!file.exists());
    assert!(fixture.game.join("mods").is_dir());
    assert_eq!(fixture.count("created_directories"), 0);
}

#[test]
fn an_interrupted_install_removes_the_directories_it_created() {
    let mut fixture = Fixture::new();
    let archive = fixture.archive("partial");
    let error = fixture.interrupted_into(&archive, "mods/nested");
    assert!(
        error.to_string().contains("injected interruption"),
        "{error}"
    );
    assert!(!fixture.game.join("mods").exists());
    assert_eq!(fixture.count("pending_created_directories"), 0);
    assert_eq!(fixture.count("created_directories"), 0);
    assert_eq!(fixture.count("pending_transactions"), 0);
}

fn crashed_install(fixture: &Fixture, relative: &str, identity: Option<&str>) {
    let game = fixture.game.to_string_lossy().into_owned();
    let connection = &fixture.store.connection;
    connection
        .execute(
            "INSERT INTO pending_transactions(id,action,status,game_path,package_id)
             VALUES ('txn-crash','install','pending',?1,'txn-crash')",
            [&game],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO pending_created_directories(transaction_id,ord,relative_path,identity)
             VALUES ('txn-crash',0,?1,?2)",
            rusqlite::params![relative, identity],
        )
        .unwrap();
}

#[test]
fn an_unproven_creation_record_never_removes_a_directory() {
    let mut fixture = Fixture::new();
    crashed_install(&fixture, "mods", None);
    fs::create_dir(fixture.game.join("mods")).unwrap();
    fixture.recover();
    assert!(fixture.game.join("mods").is_dir());
    assert_eq!(fixture.count("pending_created_directories"), 0);
    assert_eq!(fixture.count("created_directories"), 0);
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn an_occupied_rollback_directory_moves_to_the_ledger() {
    let mut fixture = Fixture::new();
    let mods = fixture.game.join("mods");
    fs::create_dir(&mods).unwrap();
    let identity = super::directory::identity(&mods).unwrap();
    fs::write(mods.join("user.txt"), b"user").unwrap();
    crashed_install(&fixture, "mods", Some(&identity));

    fixture.recover();
    assert!(mods.join("user.txt").is_file());
    assert_eq!(fixture.count("created_directories"), 1);
    fs::remove_file(mods.join("user.txt")).unwrap();
    fixture.recover();
    assert!(!mods.exists());
    assert_eq!(fixture.count("created_directories"), 0);
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn a_recreated_directory_replaces_its_stale_record() {
    let mut fixture = Fixture::new();
    let first = fixture.archive("first");
    let second = fixture.archive("second");
    let mods = fixture.game.join("mods");
    let a = fixture.install_into(&first, "mods").unwrap();
    fs::write(mods.join("user.txt"), b"user").unwrap();
    fixture.uninstall(&a.id).unwrap();
    assert_eq!(fixture.count("created_directories"), 1);

    fs::remove_dir_all(&mods).unwrap();
    let b = fixture.install_into(&second, "mods").unwrap();
    fixture.uninstall(&b.id).unwrap();
    assert!(!mods.exists());
    assert_eq!(fixture.count("created_directories"), 0);
}

#[cfg(target_os = "linux")]
#[test]
fn directories_differing_only_in_case_are_separate_on_linux() {
    let mut fixture = Fixture::new();
    let upper = fixture.archive("upper");
    let lower = fixture.archive("lower");
    let a = fixture.install_into(&upper, "mods/Foo").unwrap();
    let b = fixture.install_into(&lower, "mods/bar").unwrap();
    fixture.rename_as_an_earlier_release_recorded("mods/bar", "mods/foo");
    assert_eq!(fixture.count("created_directories"), 3);
    fixture.uninstall(&a.id).unwrap();
    assert!(!fixture.game.join("mods/Foo").exists());
    assert!(fixture.game.join("mods/foo/lower.plugin").is_file());
    assert_eq!(fixture.count("created_directories"), 2);
    fixture.uninstall(&b.id).unwrap();
    assert!(!fixture.game.join("mods").exists());
    assert_eq!(fixture.count("created_directories"), 0);
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn an_identity_failure_fails_the_install_without_a_ledger_entry() {
    let mut fixture = Fixture::new();
    let archive = fixture.archive("deep");
    let mods = fixture.game.join("mods");
    super::directory::fail_next_identity(&mods);

    let error = fixture.install_into(&archive, "mods/deep").unwrap_err();

    assert!(
        format!("{error:#}").contains("injected directory identity failure"),
        "{error:#}"
    );
    assert!(mods.is_dir(), "the unproven directory is left in place");
    assert_eq!(fixture.count("created_directories"), 0);
    assert_eq!(fixture.count("pending_created_directories"), 0);
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn an_identity_failure_in_the_content_root_leaves_no_ledger_entry() {
    let mut fixture = Fixture::new();
    let base = fixture.game.parent().unwrap().join("appdata");
    fs::create_dir_all(&base).unwrap();
    let first = base.join("mods");
    let content = first.join("content");
    super::directory::fail_next_identity(&first);
    let roots = super::journal::Roots {
        game: fixture.game.clone(),
        content: Some(content),
    };

    let error = fixture
        .store
        .ensure_content_root("txn-identity", &roots, Some(&base))
        .unwrap_err();

    assert!(
        format!("{error:#}").contains("injected directory identity failure"),
        "{error:#}"
    );
    assert!(first.is_dir(), "the unproven directory is left in place");
    assert_eq!(fixture.count("pending_created_directories"), 0);
    assert_eq!(fixture.count("created_directories"), 0);
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn an_identity_failure_while_pruning_keeps_the_ledger_row() {
    let mut fixture = Fixture::new();
    let mods = fixture.game.join("mods");
    fs::create_dir(&mods).unwrap();
    let identity = super::directory::identity(&mods).unwrap();
    let game = fixture.game.to_string_lossy().into_owned();
    fixture
        .store
        .connection
        .execute(
            "INSERT INTO created_directories(game_path,root,path_key,relative_path,identity)
             VALUES (?1,'game',?2,'mods',?3)",
            rusqlite::params![game, super::directory::case_key("mods"), identity],
        )
        .unwrap();
    super::directory::fail_next_identity(&mods);
    let roots = super::journal::Roots {
        game: fixture.game.clone(),
        content: None,
    };

    let error = fixture.store.prune_created(&roots).unwrap_err();

    assert!(
        format!("{error:#}").contains("injected directory identity failure"),
        "{error:#}"
    );
    assert_eq!(fixture.count("created_directories"), 1);
    assert!(mods.is_dir());
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn an_unavailable_identity_installs_without_a_ledger_entry() {
    let mut fixture = Fixture::new();
    let archive = fixture.archive("deep");
    let mods = fixture.game.join("mods");
    super::directory::skip_next_identity(&mods);
    let package = fixture.install_into(&archive, "mods/deep").unwrap();
    assert!(fixture.game.join("mods/deep/deep.plugin").is_file());
    assert_eq!(fixture.count("pending_created_directories"), 0);
    assert_eq!(fixture.count("created_directories"), 1);

    fixture.uninstall(&package.id).unwrap();
    assert!(mods.is_dir(), "the unproven directory is left in place");
    assert_eq!(fixture.count("created_directories"), 0);
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn an_unavailable_content_root_identity_records_no_identity() {
    let mut fixture = Fixture::new();
    let base = fixture.game.parent().unwrap().join("appdata");
    fs::create_dir_all(&base).unwrap();
    let first = base.join("mods");
    let content = first.join("content");
    super::directory::skip_next_identity(&first);
    let roots = super::journal::Roots {
        game: fixture.game.clone(),
        content: Some(content),
    };
    fixture
        .store
        .connection
        .execute(
            "INSERT INTO pending_transactions(id,action,status,game_path,package_id)
             VALUES ('txn-identity','install','pending',?1,'txn-identity')",
            [fixture.game.to_string_lossy().as_ref()],
        )
        .unwrap();

    fixture
        .store
        .ensure_content_root("txn-identity", &roots, Some(&base))
        .unwrap();

    assert!(first.is_dir());
    let rows: Vec<(String, Option<String>)> = {
        let mut statement = fixture
            .store
            .connection
            .prepare(
                "SELECT relative_path, identity FROM pending_created_directories
                 WHERE transaction_id='txn-identity' ORDER BY ord",
            )
            .unwrap();
        statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap()
    };
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0], ("mods".to_owned(), None));
    assert!(rows[1].1.is_some());
}

#[cfg(not(any(windows, target_os = "linux")))]
#[test]
fn unsupported_platforms_record_no_directory_identity() {
    let directory = tempfile::tempdir().unwrap();
    assert_eq!(
        super::directory::optional_identity(directory.path()).unwrap(),
        None
    );
}

#[cfg(not(any(windows, target_os = "linux")))]
#[test]
fn unsupported_platforms_install_without_removing_directories() {
    let mut fixture = Fixture::new();
    let archive = fixture.archive("deep");
    let package = fixture.install_into(&archive, "mods/deep").unwrap();
    assert!(fixture.game.join("mods/deep/deep.plugin").is_file());
    assert_eq!(fixture.count("created_directories"), 0);

    fixture.uninstall(&package.id).unwrap();
    assert!(fixture.game.join("mods").is_dir());
}
