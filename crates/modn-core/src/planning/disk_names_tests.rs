use super::DiskNames;
use std::collections::HashSet;
use std::fs;

fn found(entries: &[&str], destination: &str, owned: &[&str]) -> Option<String> {
    let temp = tempfile::tempdir().expect("game");
    for entry in entries {
        let path = temp.path().join(entry);
        if entry.ends_with('/') {
            fs::create_dir_all(path).expect("folder");
        } else {
            fs::create_dir_all(path.parent().expect("parent")).expect("folder");
            fs::write(path, "file").expect("file");
        }
    }
    let owned: HashSet<String> = owned.iter().map(|path| (*path).to_owned()).collect();
    DiskNames::default().second_spelling(temp.path(), destination, &owned)
}

#[test]
fn another_spelling_of_a_missing_name_is_found() {
    let disk = ["BepInEx/plugins/"];
    assert_eq!(
        found(&disk, "bepinex/plugins/a.dll", &[]).as_deref(),
        Some("BepInEx")
    );
    assert_eq!(
        found(&disk, "BepInEx/Plugins/a.dll", &[]).as_deref(),
        Some("BepInEx/plugins")
    );
    assert_eq!(found(&disk, "BepInEx/plugins/a.dll", &[]), None);
    assert_eq!(found(&disk, "other/a.dll", &[]), None);
    assert_eq!(
        found(&["Mods/A.lua"], "Mods/a.lua", &[]).as_deref(),
        Some("Mods/A.lua")
    );
}

#[test]
fn an_owned_spelling_is_ignored_and_a_user_file_below_it_is_not() {
    let owned = ["mods", "mods/a.lua"];
    assert_eq!(found(&["mods/a.lua"], "Mods/a.lua", &owned), None);
    assert_eq!(found(&["mods/b.lua"], "Mods/a.lua", &owned), None);
    assert_eq!(
        found(&["mods/B.lua"], "Mods/b.lua", &owned).as_deref(),
        Some("mods/B.lua")
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_file_below_a_second_folder_spelling_is_found() {
    let disk = ["Mods/", "mods/a.lua"];
    assert_eq!(
        found(&disk, "Mods/a.lua", &[]).as_deref(),
        Some("mods/a.lua")
    );
    assert_eq!(found(&disk, "Mods/b.lua", &[]), None);
}
