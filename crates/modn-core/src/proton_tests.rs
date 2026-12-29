use super::SteamGame;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const ROAMING: &str = "pfx/drive_c/users/steamuser/AppData/Roaming";

struct Library {
    _temp: TempDir,
    root: PathBuf,
    game: PathBuf,
}

impl Library {
    fn new(app_ids: &[&str]) -> Self {
        let temp = tempfile::tempdir().expect("library");
        let root = temp.path().canonicalize().expect("canonical library");
        let game = root.join("steamapps/common/Balatro");
        fs::create_dir_all(&game).expect("game");
        for app_id in app_ids {
            fs::write(
                root.join(format!("steamapps/appmanifest_{app_id}.acf")),
                format!(
                    "\"AppState\"\n{{\n\"appid\" \"{app_id}\"\n\"installdir\" \"Balatro\"\n}}\n"
                ),
            )
            .expect("manifest");
        }
        Self {
            _temp: temp,
            root,
            game,
        }
    }

    fn compatdata(&self, app_id: &str) -> PathBuf {
        self.root.join("steamapps").join("compatdata").join(app_id)
    }

    fn prefix(&self, app_id: &str) {
        fs::create_dir_all(self.compatdata(app_id).join(ROAMING)).expect("prefix");
    }

    fn appdata(&self) -> Result<PathBuf, String> {
        SteamGame::locate(&self.game)
            .expect("Steam game")
            .appdata()
            .map_err(|error| format!("{error:#}"))
    }
}

fn same_folder(left: &Path, right: &Path) -> bool {
    left.canonicalize().expect("left") == right.canonicalize().expect("right")
}

#[test]
fn appdata_is_the_roaming_folder_of_the_game_prefix() {
    let library = Library::new(&["2379780"]);
    library.prefix("2379780");
    library.prefix("1091500");

    let appdata = library.appdata().expect("appdata");

    assert!(same_folder(
        &appdata,
        &library.compatdata("2379780").join(ROAMING)
    ));
}

#[test]
fn a_folder_beside_common_is_no_steam_game() {
    let library = Library::new(&["2379780"]);
    let beside = library.root.join("steamapps/downloading/Balatro");
    fs::create_dir_all(&beside).expect("folder");

    assert!(SteamGame::locate(&library.game).is_some());
    assert!(SteamGame::locate(&beside).is_none());
}

#[test]
fn a_game_that_never_ran_asks_for_one_start() {
    let library = Library::new(&["2379780"]);
    library.prefix("1091500");

    let error = library.appdata().expect_err("no prefix");

    assert!(error.contains("start it once through Steam"), "{error}");
}

#[test]
fn a_shared_game_folder_uses_the_only_prefix_and_refuses_a_choice() {
    let library = Library::new(&["2379780", "2379781"]);
    library.prefix("2379781");
    let appdata = library.appdata().expect("only prefix");
    assert!(same_folder(
        &appdata,
        &library.compatdata("2379781").join(ROAMING)
    ));

    library.prefix("2379780");
    let error = library.appdata().expect_err("two prefixes");
    assert!(error.contains("cannot choose one"), "{error}");
}

#[test]
fn a_file_inside_the_prefix_path_is_refused() {
    let library = Library::new(&["2379780"]);
    fs::create_dir_all(library.compatdata("2379780")).expect("compatdata");
    fs::write(library.compatdata("2379780").join("pfx"), b"file").expect("file");

    let error = library.appdata().expect_err("file");

    assert!(error.contains("not a directory"), "{error}");
}

#[test]
fn a_folder_that_steam_does_not_list_is_not_a_steam_game() {
    let library = Library::new(&["2379780"]);
    let unlisted = library.root.join("steamapps/common/Other");
    let outside = library.root.join("Balatro");
    fs::create_dir_all(&unlisted).expect("unlisted");
    fs::create_dir_all(&outside).expect("outside");

    assert!(SteamGame::locate(&unlisted).is_none());
    assert!(SteamGame::locate(&outside).is_none());
}

#[cfg(unix)]
#[test]
fn a_link_inside_the_prefix_path_is_refused() {
    let library = Library::new(&["2379780"]);
    library.prefix("1");
    let outside = tempfile::tempdir().expect("outside");
    fs::create_dir_all(outside.path().join(ROAMING)).expect("outside prefix");
    std::os::unix::fs::symlink(outside.path(), library.compatdata("2379780")).expect("link");

    let error = library.appdata().expect_err("link");

    assert!(error.contains("must not contain a link"), "{error}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_content_root_starts_in_the_game_prefix() {
    let library = Library::new(&["2379780"]);
    let missing = crate::content_root::appdata_directory(&library.game).expect_err("no prefix");
    assert!(format!("{missing:#}").contains("start it once through Steam"));

    library.prefix("2379780");
    let base = crate::content_root::appdata_directory(&library.game).expect("prefix");
    let spec = crate::game_modules::ContentRootSpec {
        base: "appdata".into(),
        path: "Balatro/Mods".into(),
    };
    let (_, root) = crate::content_root::resolve(&library.game, &spec, &base).expect("root");
    assert_eq!(
        root,
        library
            .compatdata("2379780")
            .join(ROAMING)
            .join("Balatro/Mods")
    );

    fs::create_dir(base.join("balatro")).expect("other spelling");
    let error = crate::content_root::resolve(&library.game, &spec, &base).expect_err("collision");
    assert!(format!("{error:#}").contains("CASE_COLLISION"), "{error:#}");
}
