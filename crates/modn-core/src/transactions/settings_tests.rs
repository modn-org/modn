use super::catalog_tests::{plan, reference, Fixture};
use super::install::Fault;
use super::settings::{in_folders, meets_folders, recorded_folders};
use super::withdrawal::{RemovalCommit, WithdrawalKind};
use super::{CatalogRelease, ManagedPackage, NativeInjectorPolicy};
use crate::planning::InstallPlan;
use crate::state::Store;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use zip::write::SimpleFileOptions;

const SETTINGS: &str = "addons/config/base.cfg";
const EDIT: &str = "the edit of the player";

struct World {
    fixture: Fixture,
    base: ManagedPackage,
}

fn release_archive(folder: &Path, version: &str) -> PathBuf {
    let path = folder.join(format!("{version}.zip"));
    let mut zip = zip::ZipWriter::new(File::create(&path).expect("archive"));
    for name in ["base.cfg", "base.plugin", "more.plugin"] {
        zip.start_file(format!("pack/{name}"), SimpleFileOptions::default())
            .expect("entry");
        zip.write_all(version.as_bytes()).expect("bytes");
    }
    zip.finish().expect("archive");
    path
}

fn settings_plan(game: &Path, archive: &Path, kept: bool) -> InstallPlan {
    let mut plan = plan(game, archive);
    plan.settings_folders = vec!["addons/config".into()];
    plan.operations[0].destination = SETTINGS.into();
    if kept {
        plan.operations.remove(0);
        plan.kept_settings = vec![SETTINGS.into()];
    }
    plan
}

fn release(name: &str) -> CatalogRelease {
    CatalogRelease::new(reference(name), Vec::new())
}

impl World {
    fn new() -> Self {
        Self::with_folders(&["addons/config"])
    }

    fn with_folders(folders: &[&str]) -> Self {
        let mut fixture = Fixture::new();
        let game = fixture.game.clone();
        let archive = release_archive(&game, "old");
        let mut plan = settings_plan(&game, &archive, false);
        plan.settings_folders = folders.iter().map(ToString::to_string).collect();
        let allow = NativeInjectorPolicy::Refuse;
        let base = fixture
            .store
            .install_catalog_release(&game, &archive, &plan, &release("base"), allow)
            .expect("install");
        Self { fixture, base }
    }

    fn update(&mut self, kept: bool, fault: Option<Fault>) -> anyhow::Result<ManagedPackage> {
        let game = self.fixture.game.clone();
        let archive = release_archive(&game, "new");
        let plan = settings_plan(&game, &archive, kept);
        self.fixture.store.update_inner(
            &game,
            &self.base.id,
            &archive,
            &plan,
            &release("base"),
            &[],
            NativeInjectorPolicy::Refuse,
            fault,
        )
    }

    fn crash_uninstall(&mut self) {
        let game = self.fixture.game.clone();
        let store = &mut self.fixture.store;
        let _guard = super::journal::lock_store(store).expect("lock");
        store
            .uninstall_kind_locked(
                &game,
                &self.base.id,
                WithdrawalKind::StandaloneUninstall,
                Some(Fault::CrashAfter(1)),
                &mut RemovalCommit::default(),
            )
            .expect_err("a crash");
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.fixture.game.join(path)).expect("file")
    }

    fn edit(&self) {
        fs::write(self.fixture.game.join(SETTINGS), EDIT).expect("edit");
    }

    fn recover(&mut self, version: &str) {
        assert!(self.fixture.store.recover().expect("recover") > 0);
        assert!(self.fixture.store.pending().expect("pending").is_empty());
        for file in ["addons/base.plugin", "addons/more.plugin"] {
            assert_eq!(self.read(file), version);
        }
        let packages = self.fixture.store.installed(&self.fixture.game);
        let mut packages = packages.expect("packages");
        assert_eq!(packages.len(), 1);
        self.base = packages.remove(0);
    }
}

#[test]
fn a_stop_in_an_update_or_an_uninstall_leaves_the_settings_as_they_were() {
    for edited in [true, false] {
        let placed = if edited { 2 } else { 3 };
        for files in 1..=placed + 1 {
            let version = if files > placed { "new" } else { "old" };
            let settings = if edited { EDIT } else { version };
            let mut world = World::new();
            if edited {
                world.edit();
            }
            world
                .update(edited, Some(Fault::CrashAfter(files)))
                .expect_err("a crash");
            world.recover(version);
            assert_eq!(world.read(SETTINGS), settings, "update, {files} files");
            let id = world.base.id.clone();
            world.fixture.uninstall(&id).expect("uninstall");
            assert_eq!(world.fixture.game.join(SETTINGS).exists(), edited);
        }
        let mut world = World::new();
        if edited {
            world.edit();
        }
        world.crash_uninstall();
        world.recover("old");
        assert_eq!(world.read(SETTINGS), if edited { EDIT } else { "old" });
    }
}

#[test]
fn an_unfinished_change_keeps_its_records_until_its_recovery() {
    let mut world = World::new();
    world
        .update(false, Some(Fault::CrashAfter(3)))
        .expect_err("a crash");
    let records = world.fixture.count("managed_files");
    world.edit();
    let error = world.update(false, None).expect_err("unfinished");
    assert!(error.to_string().contains("unfinished"), "{error:#}");
    assert_eq!(world.fixture.count("managed_files"), records);
}

#[test]
fn only_a_changed_settings_file_leaves_the_records() {
    let mut world = World::new();
    fs::write(world.fixture.game.join("addons/more.plugin"), EDIT).expect("edit");
    let id = world.base.id.clone();
    world.fixture.uninstall(&id).expect_err("a changed plug-in");
    assert_eq!(world.fixture.count("managed_files"), 3);

    world.edit();
    world.fixture.uninstall(&id).expect_err("a changed plug-in");
    assert_eq!(world.fixture.count("managed_files"), 2);
    assert_eq!(world.read(SETTINGS), EDIT);
}

#[test]
fn a_folder_that_the_module_names_later_counts_from_the_next_update() {
    let mut world = World::with_folders(&[]);
    world.edit();
    world.update(true, None).expect("update");
    assert_eq!(world.read(SETTINGS), EDIT);
    assert_eq!(world.read("addons/base.plugin"), "new");
}

#[test]
fn a_recovery_of_a_stopped_install_leaves_an_edit() {
    let mut world = World::new();
    let game = world.fixture.game.clone();
    let store = &mut world.fixture.store;
    let stack = store.begin_stack(&game).expect("stack");
    store
        .connection
        .execute(
            "INSERT INTO pending_stack_packages(stack_id,ord,package_id) VALUES (?1,0,?2)",
            [&stack, &world.base.id],
        )
        .expect("member");
    world.edit();
    assert_eq!(world.fixture.store.recover().expect("recover"), 1);
    assert_eq!(world.read(SETTINGS), EDIT);
    assert!(!game.join("addons/base.plugin").exists());
    assert_eq!(world.fixture.count("managed_packages"), 0);
}

#[test]
fn a_file_that_the_game_writes_right_now_stays_with_its_mod() {
    let world = World::new();
    let path = world.fixture.game.join(SETTINGS);
    fs::write(&path, "").expect("the game starts to write");
    let game = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        fs::write(path, "old").expect("the game writes the same text");
    });
    let store = &world.fixture.store;
    store.release_changed_settings().expect("release");
    game.join().expect("game");
    assert_eq!(world.fixture.count("managed_files"), 3);
}

#[test]
fn an_edit_during_the_wait_also_leaves_the_records() {
    let world = World::with_folders(&["addons"]);
    world.edit();
    let second = world.fixture.game.join("addons/more.plugin");
    let game = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        fs::write(second, EDIT).expect("the game writes a second file");
    });
    let store = &world.fixture.store;
    store.release_changed_settings().expect("release");
    game.join().expect("game");
    assert_eq!(world.fixture.count("managed_files"), 1);
}

#[test]
fn a_start_of_the_game_needs_no_write() {
    let world = World::new();
    let state = world.fixture.store.state_root.join("state.sqlite");
    let store = Store::open_readonly(&state).expect("read-only");
    world.edit();
    super::lock_transactions(&store).expect("lock");
}

#[test]
fn a_settings_folder_covers_only_the_files_below_it() {
    let folders = ["BepInEx/config".to_owned()];
    assert!(in_folders(&folders, "BepInEx/config/sub/a.cfg"));
    assert!(meets_folders(&folders, "BepInEx"));
    assert_eq!(
        in_folders(&folders, "bepinex/Config/sub/a.cfg"),
        cfg!(windows)
    );
    assert_eq!(meets_folders(&folders, "bepinex"), cfg!(windows));
    assert!(meets_folders(&folders, "BepInEx/config/sub"));
    assert!(!meets_folders(&folders, "BepInEx/configs"));
    for other in [
        "BepInEx/config.cfg",
        "BepInEx/configs/a.cfg",
        "config/a.cfg",
    ] {
        assert!(!in_folders(&folders, other), "{other}");
    }
}

#[test]
fn the_last_install_names_the_settings_folders_of_a_game() {
    let world = World::new();
    let Fixture { store, game, .. } = &world.fixture;
    let new = ["addons/settings".to_owned(), "saves".to_owned()];
    store.record_settings_folders(game, &new).expect("record");
    let recorded = recorded_folders(&store.connection, &game.to_string_lossy());
    assert_eq!(recorded.expect("folders"), new);
}

#[test]
fn a_store_that_reads_a_released_file_refuses_a_write() {
    let world = World::new();
    world.edit();
    let state = world.fixture.store.state_root.join("state.sqlite");
    let store = Store::open_readonly(&state).expect("read-only");
    let packages = store.installed(&world.fixture.game).expect("packages");
    assert_eq!(packages[0].files.len(), 2);
    store
        .record_settings_folders(&world.fixture.game, &[])
        .expect_err("a write");
}
