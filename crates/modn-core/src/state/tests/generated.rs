use super::Store;
use crate::state::generated::{self, GeneratedFileRecord, PendingDeployRecord};
use rusqlite::params;
use std::fs;
use std::path::PathBuf;
use tempfile::{tempdir, TempDir};

fn installation(temp: &TempDir, name: &str) -> PathBuf {
    let path = temp.path().join(name);
    fs::create_dir(&path).unwrap();
    path.canonicalize().unwrap()
}

fn generated(path: &str, deploy: &str) -> GeneratedFileRecord {
    GeneratedFileRecord {
        root: "game".to_owned(),
        relative_path: path.to_owned(),
        deploy_id: deploy.to_owned(),
        blake3: "aa".to_owned(),
        bytes: 3,
    }
}

#[test]
fn generated_files_round_trip_and_replace_one_installation() {
    let temp = tempdir().unwrap();
    let store = Store::open(&temp.path().join("state.sqlite")).unwrap();
    let game = installation(&temp, "game");
    let other = installation(&temp, "other");
    let first = vec![
        GeneratedFileRecord {
            root: "content".to_owned(),
            relative_path: "mods/one.bin".to_owned(),
            deploy_id: "deploy-one".to_owned(),
            blake3: "bb".to_owned(),
            bytes: 4,
        },
        generated("r6/cache/modded/two.bin", "deploy-one"),
    ];
    store.replace_generated_files(&game, &first).unwrap();
    assert_eq!(store.generated_files(&game).unwrap(), first);
    store
        .replace_generated_files(&other, &[generated("mods/other.bin", "other-deploy")])
        .unwrap();

    let second = vec![generated("r6/cache/modded/two.bin", "deploy-two")];
    store.replace_generated_files(&game, &second).unwrap();
    assert_eq!(store.generated_files(&game).unwrap(), second);
    assert_eq!(
        store.generated_files(&other).unwrap(),
        [generated("mods/other.bin", "other-deploy")]
    );
}

#[test]
fn replacing_generated_files_inside_a_transaction_rolls_back() {
    let temp = tempdir().unwrap();
    let store = Store::open(&temp.path().join("state.sqlite")).unwrap();
    let game = installation(&temp, "game");
    let records = [generated("mods/one.bin", "deploy-one")];

    let transaction = store.connection.unchecked_transaction().unwrap();
    generated::replace_generated_files(&transaction, &game, &records).unwrap();
    assert_eq!(
        generated::list_generated_files(&transaction, &game).unwrap(),
        records
    );
    transaction.rollback().unwrap();
    assert!(store.generated_files(&game).unwrap().is_empty());
}

#[test]
fn pending_deploys_round_trip_and_delete() {
    let temp = tempdir().unwrap();
    let store = Store::open(&temp.path().join("state.sqlite")).unwrap();
    let game = installation(&temp, "game").to_string_lossy().into_owned();
    store
        .connection
        .execute(
            "INSERT INTO pending_transactions
             (id, action, status, game_path, package_id)
             VALUES ('tx','deploy','pending',?1,'')",
            params![game],
        )
        .unwrap();
    let record = PendingDeployRecord {
        transaction_id: "tx".to_owned(),
        snapshot: "deploy-abc".to_owned(),
        tool: "tools/redmod/bin/redMod.exe".to_owned(),
        args: vec!["deploy".to_owned()],
        outputs: vec!["mods".to_owned(), "r6/cache/modded".to_owned()],
    };
    store.insert_pending_deploy(&record).unwrap();
    assert_eq!(
        generated::read_pending_deploy(&store.connection, "tx").unwrap(),
        Some(record.clone())
    );
    assert_eq!(
        store.read_pending_deploy("missing").unwrap(),
        None,
        "an absent pending deploy is not an error"
    );
    store.delete_pending_deploy("tx").unwrap();
    assert_eq!(store.read_pending_deploy("tx").unwrap(), None);
}

#[test]
fn managed_file_keys_lists_only_one_installation() {
    let temp = tempdir().unwrap();
    let store = Store::open(&temp.path().join("state.sqlite")).unwrap();
    let game = installation(&temp, "game");
    let other = installation(&temp, "other").to_string_lossy().into_owned();
    let game_text = game.to_string_lossy().into_owned();
    for (package, installation) in [("game-package", &game_text), ("other-package", &other)] {
        store
            .connection
            .execute(
                "INSERT INTO managed_packages(id,game_path,archive_blake3)
                 VALUES (?1,?2,'hash')",
                params![package, installation],
            )
            .unwrap();
    }
    for (package, installation, root, path) in [
        ("game-package", &game_text, "content", "mods/one.bin"),
        ("game-package", &game_text, "game", "r6/scripts/two.reds"),
        ("other-package", &other, "game", "mods/other.bin"),
    ] {
        store
            .connection
            .execute(
                "INSERT INTO managed_files
                 (game_path, root, path_key, relative_path, package_id, blake3, bytes)
                 VALUES (?1,?2,?3,?3,?4,'aa',1)",
                params![installation, root, path, package],
            )
            .unwrap();
    }
    assert_eq!(
        store.managed_file_keys(&game).unwrap(),
        [
            ("content".to_owned(), "mods/one.bin".to_owned()),
            ("game".to_owned(), "r6/scripts/two.reds".to_owned()),
        ]
    );
}
