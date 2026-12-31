use super::tests::{game, strings};
use super::*;

#[test]
fn collection_arguments_name_one_checked_collection() {
    assert_eq!(
        strings(collection_suggest(&game()).expect("valid game")),
        [
            "--game",
            "balatro",
            "collection",
            "suggest",
            "--path",
            r"C:\games\balatro"
        ]
    );
    assert_eq!(
        strings(collection_decline("balatro", "main", "essentials").expect("valid ids")),
        ["collection", "decline", "main/balatro/essentials"]
    );
    assert_eq!(
        strings(
            collection_install(
                &game(),
                "main",
                "essentials",
                &["lovely".to_string()],
                true,
                &["bin/a.exe".to_string()]
            )
            .expect("valid ids")
        ),
        [
            "--game",
            "balatro",
            "collection",
            "install",
            "main/balatro/essentials",
            "--yes",
            "--path",
            r"C:\games\balatro",
            "--allow-native-injector",
            "--skip",
            "lovely",
            "--allow-executable",
            "bin/a.exe"
        ]
    );
    assert_eq!(
        strings(featured_collection("balatro").expect("valid game")),
        [
            "--game",
            "balatro",
            "collection",
            "show",
            "main/balatro/featured"
        ]
    );
    assert!(featured_collection("--x").is_err());
}

#[test]
fn collection_list_names_one_game_and_refuses_a_flag() {
    assert_eq!(
        strings(collection_list("balatro").expect("valid game")),
        ["collection", "list", "--game", "balatro"]
    );
    assert!(collection_list("--x").is_err());
    assert!(collection_decline("balatro", "main", "--yes").is_err());
    assert!(
        collection_install(&game(), "main", "essentials", &["--x".into()], false, &[]).is_err()
    );
}

#[test]
fn pin_and_recover_arguments() {
    assert_eq!(
        strings(pin(&game(), "txn-1", true).expect("valid package")),
        [
            "--game",
            "balatro",
            "pin",
            "txn-1",
            "--path",
            r"C:\games\balatro"
        ]
    );
    assert_eq!(
        strings(pin(&game(), "txn-1", false).expect("valid package"))[2],
        "unpin"
    );
    assert!(pin(&game(), "--yes", true).is_err());
    assert!(pin(&game(), "", true).is_err());
    assert_eq!(
        strings(recover("balatro").expect("valid game")),
        ["--game", "balatro", "recover", "--yes"]
    );
    assert!(recover("--x").is_err());
}

#[test]
fn pack_import_arguments_need_an_absolute_pack_path() {
    let pack = std::env::temp_dir().join("setup.json");
    assert_eq!(
        strings(pack_import(&game(), &pack, false, &[]).expect("absolute")),
        [
            "--game",
            "balatro",
            "pack",
            "import",
            pack.to_str().expect("text"),
            "--yes",
            "--path",
            r"C:\games\balatro"
        ]
    );
    assert!(pack_import(&game(), Path::new("--yes"), false, &[]).is_err());
    assert!(pack_import(&game(), Path::new("setup.json"), false, &[]).is_err());
}
