use super::catalog_tests::{plan_into, reference};
use super::install::Fault;
use super::journal::lock_store;
use super::profile_switch::{profile_switch, ProfileSwitchOptions};
use super::standing::Standing;
use super::withdrawal::RemovalCommit;
use super::{CatalogRelease, ManagedPackage, NativeInjectorPolicy};
use crate::error::{code_of, ErrorCode};
use crate::history::HistoryKind;
use crate::profiles::{self, Placement};
use std::collections::BTreeMap;
use std::fs;

mod world;
use world::World;

type Files<'a> = &'a [(&'a str, &'a str)];
type Snapshot = (BTreeMap<String, String>, Vec<[String; 5]>, Vec<[String; 5]>);

#[test]
fn winner_keeps_its_shared_file_and_its_priority() {
    let mut world = World::new();
    let below = world.install("below", &[("shared", "below"), ("own", "below own")]);
    let top = world.install("top", &[("shared", "top v1")]);
    fs::remove_file(world.cached("below")).expect("the update must not need this archive");

    let updated = world
        .update(&top, "top", &[("shared", "top v2")], None)
        .expect("update");

    world.assert_tree(&[("shared", "top v2"), ("own", "below own")]);
    assert_eq!(world.winner("shared"), Some(updated.id.clone()));
    assert_eq!(world.rows("file_claims").len(), 3);
    let game = world.fixture.game.clone();
    let members = &profiles::list(&world.fixture.store, &game).expect("profiles")[0].packages;
    assert_eq!(members[0].package_id, updated.id);
    assert_eq!(members[1].package_id, below.id);
}

#[test]
fn shadowed_claim_changes_without_a_change_on_disk() {
    let mut world = World::new();
    let below = world.install("below", &[("shared", "below v1"), ("own", "v1")]);
    let top = world.install("top", &[("shared", "top")]);

    let updated = world
        .update(
            &below,
            "below",
            &[("shared", "below v2"), ("own", "v2")],
            None,
        )
        .expect("update");

    world.assert_tree(&[("shared", "top"), ("own", "v2")]);
    assert_eq!(world.winner("shared"), Some(top.id.clone()));
    assert_eq!(updated.files.len(), 1, "a package lists the files it wins");
    let record = world
        .fixture
        .store
        .history(None)
        .expect("history")
        .remove(0);
    let recorded = &record.packages[0].files;
    assert_eq!(recorded.len(), 2);
    assert!(recorded.iter().all(|file| file.digest_after.is_some()));
    world.fixture.uninstall(&top.id).expect("uninstall");
    world.assert_tree(&[("shared", "below v2"), ("own", "v2")]);
}

#[test]
fn added_path_follows_the_priority_order() {
    let mut world = World::new();
    let below = world.install("below", &[("a", "below a")]);
    let middle = world.install("middle", &[("b", "middle b"), ("c", "middle c")]);
    let top = world.install("top", &[("c", "top c")]);

    let below = world
        .update(&below, "below", &[("a", "below a"), ("b", "below b")], None)
        .expect("a lower package adds a path");
    world.assert_tree(&[("a", "below a"), ("b", "middle b"), ("c", "top c")]);
    assert_eq!(world.winner("b"), Some(middle.id.clone()));

    let top = world
        .update(&top, "top", &[("c", "top c"), ("b", "top b")], None)
        .expect("a higher package adds a path");
    world.assert_tree(&[("a", "below a"), ("b", "top b"), ("c", "top c")]);
    assert_eq!(world.winner("b"), Some(top.id.clone()));
    assert_eq!(world.winner("a"), Some(below.id));
    world.fixture.uninstall(&top.id).expect("uninstall");
    world.assert_tree(&[("a", "below a"), ("b", "middle b"), ("c", "middle c")]);
}

#[test]
fn dropped_path_returns_the_next_claimants_bytes() {
    let mut world = World::new();
    world.install("bottom", &[("shared", "bottom")]);
    let middle = world.install("middle", &[("shared", "middle")]);
    let top = world.install("top", &[("shared", "top"), ("own", "v1")]);

    world
        .update(&top, "top", &[("own", "v2")], None)
        .expect("update");

    world.assert_tree(&[("shared", "middle"), ("own", "v2")]);
    assert_eq!(world.winner("shared"), Some(middle.id));
}

#[test]
fn dropped_path_without_the_claimants_archive_changes_nothing() {
    let mut world = World::new();
    world.install("below", &[("shared", "below")]);
    let top = world.install("top", &[("shared", "top"), ("own", "v1")]);
    fs::remove_dir_all(world.fixture.store.state_root.join("cache")).expect("remove cache");
    let before = world.snapshot();

    let error = world
        .update(&top, "top", &[("own", "v2")], None)
        .expect_err("missing archive");

    assert_eq!(
        code_of(&error),
        Some(ErrorCode::ProfileArchiveMissing),
        "{error:#}"
    );
    assert_eq!(world.snapshot(), before);
    assert!(world.fixture.store.pending().expect("pending").is_empty());
}

#[test]
fn an_update_that_cannot_keep_its_archive_moves_no_file() {
    let mut world = World::new();
    let top = world.install("top", &[("own", "v1")]);
    let archive = world.archive("next", &[("own", "v2")]);
    let cache = world.fixture.store.state_root.join("cache");
    fs::remove_dir_all(&cache).expect("remove cache");
    fs::write(&cache, b"a file blocks the folder").expect("block");
    let before = world.snapshot();

    let error = world
        .update_from(&top, "top", &archive, None)
        .expect_err("no copy");

    let message = format!("{error:#}");
    assert!(message.starts_with("cannot keep a copy of"), "{message}");
    assert_eq!(world.snapshot(), before);
}

#[test]
fn package_of_an_inactive_profile_updates_without_a_change_on_disk() {
    let mut world = World::new();
    let game = world.fixture.game.clone();
    let top = world.install("top", &[("shared", "top v1"), ("own", "v1")]);
    profiles::create(&mut world.fixture.store, &game, "other", None).expect("create");
    profile_switch(
        &mut world.fixture.store,
        &game,
        "other",
        ProfileSwitchOptions::default(),
    )
    .expect("switch");
    world.install("below", &[("shared", "below")]);

    world
        .update(
            &top,
            "top",
            &[("shared", "top v2"), ("own", "v2"), ("added", "new")],
            None,
        )
        .expect("update");
    world.assert_tree(&[("shared", "below")]);

    profile_switch(
        &mut world.fixture.store,
        &game,
        "default",
        ProfileSwitchOptions::default(),
    )
    .expect("switch back");
    world.assert_tree(&[("shared", "top v2"), ("own", "v2"), ("added", "new")]);
}

#[test]
fn disabled_package_stays_off_the_disk() {
    let mut world = World::new();
    let game = world.fixture.game.clone();
    world.install("below", &[("shared", "below")]);
    let top = world.install("top", &[("shared", "top v1")]);
    world
        .fixture
        .store
        .profile_toggle(&game, "default", &top.id, false)
        .expect("disable");
    world.assert_tree(&[("shared", "below")]);

    let top = world
        .update(&top, "top", &[("shared", "top v2")], None)
        .expect("update");
    world.assert_tree(&[("shared", "below")]);
    world
        .fixture
        .store
        .profile_toggle(&game, "default", &top.id, true)
        .expect("enable");
    world.assert_tree(&[("shared", "top v2")]);
}

#[test]
fn update_follows_ranks_that_are_not_applied_yet() {
    let mut world = World::new();
    let game = world.fixture.game.clone();
    let below = world.install("below", &[("shared", "below")]);
    let top = world.install("top", &[("shared", "top v1"), ("own", "v1")]);
    profiles::set_priority(
        &mut world.fixture.store,
        &game,
        "default",
        &below.id,
        Placement::Rank(1),
    )
    .expect("raise");

    world
        .update(&top, "top", &[("shared", "top v2"), ("own", "v2")], None)
        .expect("update");

    world.assert_tree(&[("shared", "below"), ("own", "v2")]);
    assert_eq!(world.winner("shared"), Some(below.id));
}

#[test]
fn exclusive_directory_does_not_swallow_a_shadowed_claim() {
    let mut world = World::new();
    let game = world.fixture.game.clone();
    let mut packages = Vec::new();
    for (mod_id, contents) in [("below", "below"), ("top", "top v1")] {
        let archive = world.archive(mod_id, &[("shared", contents)]);
        packages.push(
            world
                .fixture
                .store
                .install_catalog_release(
                    &game,
                    &archive,
                    &plan_into(&game, &archive, "addons/pack"),
                    &CatalogRelease::new(reference(mod_id), Vec::new()),
                    NativeInjectorPolicy::Refuse,
                )
                .expect("install"),
        );
    }
    let claims = world.rows("file_claims");
    let archive = world.archive("top-next", &[("shared", "top v2")]);
    let mut proposal = plan_into(&game, &archive, "addons/pack");
    proposal.operations[0].owned_directory = Some("addons/pack".into());

    let error = world
        .fixture
        .store
        .update_catalog_release(
            &game,
            &packages[1].id,
            &archive,
            &proposal,
            &CatalogRelease::new(reference("top"), Vec::new()),
            NativeInjectorPolicy::Refuse,
            &[],
        )
        .expect_err("overlap");

    assert!(
        format!("{error:#}").contains("exclusive directory must not preexist"),
        "{error:#}"
    );
    assert_eq!(world.rows("file_claims"), claims);
    assert_eq!(
        fs::read_to_string(game.join("addons/pack/shared")).expect("bytes"),
        "top v1"
    );
}

#[test]
fn one_undo_restores_a_shadowed_and_a_dropped_path() {
    let mut world = World::new();
    world.install("below", &[("dropped", "below"), ("own", "v0")]);
    let middle = world.install(
        "middle",
        &[("dropped", "middle v1"), ("covered", "middle v1")],
    );
    world.install("top", &[("covered", "top")]);
    let tree = world.tree();
    let old = world.archives.path().join("middle.zip");
    let middle = world
        .update(&middle, "middle", &[("covered", "middle v2")], None)
        .expect("update");
    world.assert_tree(&[("dropped", "below"), ("covered", "top"), ("own", "v0")]);

    let game = world.fixture.game.clone();
    let record = world
        .fixture
        .store
        .history(None)
        .expect("history")
        .remove(0);
    assert_eq!(record.kind, HistoryKind::Update);
    let expected: Vec<_> = record.packages[0]
        .files
        .iter()
        .filter(|file| file.digest_before.is_some())
        .cloned()
        .collect();
    assert_eq!(expected.len(), 2);
    let restored = world
        .fixture
        .store
        .update_catalog_release_checked(
            &game,
            &middle.id,
            &old,
            &plan_into(&game, &old, "addons"),
            &CatalogRelease::new(reference("middle"), Vec::new()),
            NativeInjectorPolicy::Refuse,
            &[],
            &expected,
        )
        .expect("undo");
    assert_eq!(world.tree(), tree);
    assert_eq!(world.winner("dropped"), Some(restored.id));
}

const MIDDLE_V1: Files<'_> = &[
    ("covered", "middle v1"),
    ("dropped", "middle v1"),
    ("kept", "middle v1"),
];
const MIDDLE_V2: Files<'_> = &[
    ("added", "middle v2"),
    ("covered", "middle v2"),
    ("kept", "middle v2"),
    ("own", "middle v2"),
];

fn layered() -> (World, ManagedPackage) {
    let mut world = World::new();
    world.install(
        "below",
        &[("added", "below"), ("dropped", "below"), ("kept", "below")],
    );
    let middle = world.install("middle", MIDDLE_V1);
    world.install("top", &[("covered", "top")]);
    (world, middle)
}

#[test]
fn crash_during_the_withdrawal_restores_the_old_release() {
    for step in 1..=2 {
        let (mut world, middle) = layered();
        let before = world.snapshot();
        let game = world.fixture.game.clone();
        let next = world.archive("middle-next", MIDDLE_V2);
        let proposal = plan_into(&game, &next, "addons");
        let guard = lock_store(&world.fixture.store).expect("lock");
        let rewritten = Standing::of(&world.fixture.store, &game, &middle.id)
            .expect("standing")
            .written_paths(&proposal);
        world
            .fixture
            .store
            .withdraw_for_update_locked(
                &game,
                &middle.id,
                &rewritten,
                Some(Fault::CrashAfter(step)),
                &mut RemovalCommit::default(),
            )
            .expect_err("injected stop");
        drop(guard);
        assert_ne!(world.tree(), before.0, "step {step} changed the disk");
        assert_eq!(world.fixture.store.recover().expect("recover"), 1);
        assert_eq!(world.snapshot(), before, "step {step}");
    }
}

#[test]
fn crash_during_the_copy_restores_the_old_release() {
    let mut stopped = 0;
    for step in 1..=4 {
        for fault in [Fault::CrashAfter(step), Fault::FailAfter(step)] {
            let (mut world, middle) = layered();
            let before = world.snapshot();
            let Err(_) = world.update(&middle, "middle", MIDDLE_V2, Some(fault)) else {
                continue;
            };
            stopped += 1;
            if matches!(fault, Fault::CrashAfter(_)) {
                assert_ne!(world.tree(), before.0, "step {step} changed the disk");
                assert_eq!(world.fixture.store.recover().expect("recover"), 2);
            }
            assert_eq!(world.snapshot(), before, "step {step}");
            assert!(world.fixture.store.pending().expect("pending").is_empty());
        }
    }
    assert!(stopped >= 6, "three written files stop six runs: {stopped}");
}

#[test]
fn crash_after_the_commit_keeps_the_new_release() {
    let (mut world, middle) = layered();
    world
        .update(
            &middle,
            "middle",
            MIDDLE_V2,
            Some(Fault::CrashAfter(usize::MAX)),
        )
        .expect_err("injected stop");
    assert_eq!(world.fixture.store.pending().expect("pending").len(), 2);
    assert_eq!(world.fixture.store.recover().expect("recover"), 2);
    world.assert_tree(&[
        ("added", "middle v2"),
        ("covered", "top"),
        ("dropped", "below"),
        ("kept", "middle v2"),
        ("own", "middle v2"),
    ]);
    assert_eq!(
        world
            .fixture
            .store
            .installed(&world.fixture.game)
            .expect("list")
            .len(),
        3
    );
}
