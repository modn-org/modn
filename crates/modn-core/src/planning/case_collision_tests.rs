use super::{existing_spelling, Spellings};
use std::fs;

#[test]
fn a_second_spelling_of_a_file_or_folder_conflicts() {
    let mut known = Spellings::default();
    known.insert("game", "R6/Scripts/one.reds");

    assert!(known.conflicts("game", "R6/Scripts/ONE.reds"));
    assert!(known.conflicts("game", "R6/scripts/two.reds"));
    assert!(known.conflicts("game", "r6/tweaks/two.yaml"));
    assert!(!known.conflicts("game", "R6/Scripts/two.reds"));
    assert!(!known.conflicts("game", "R6/Tweaks/two.yaml"));
    assert!(!known.conflicts("content", "r6/scripts/one.reds"));
}

#[test]
fn an_existing_entry_is_found_under_its_other_spelling() {
    let temp = tempfile::tempdir().expect("folder");
    fs::create_dir(temp.path().join("BepInEx")).expect("entry");

    assert_eq!(
        existing_spelling(temp.path(), "bepinex").as_deref(),
        Some("BepInEx")
    );
    assert_eq!(existing_spelling(temp.path(), "BepInEx"), None);
    assert_eq!(existing_spelling(temp.path(), "plugins"), None);
    assert_eq!(existing_spelling(&temp.path().join("absent"), "a"), None);
}

#[cfg(target_os = "linux")]
#[test]
fn a_destination_beside_another_spelling_is_refused() {
    use crate::planning::existing_destination_issue;

    let temp = tempfile::tempdir().expect("game");
    fs::create_dir_all(temp.path().join("BepInEx/plugins")).expect("folders");

    for refused in ["bepinex/plugins/a.dll", "BepInEx/Plugins/a.dll"] {
        assert_eq!(
            existing_destination_issue(temp.path(), refused, false),
            Some(super::CODE),
            "{refused}"
        );
    }
    assert_eq!(
        existing_destination_issue(temp.path(), "BepInEx/plugins/a.dll", false),
        None
    );
}
