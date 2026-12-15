use super::*;

fn game() -> Game {
    Game {
        game_id: "cyberpunk-2077".to_owned(),
        path: PathBuf::from(r"C:\Game"),
    }
}

fn strings(args: &[OsString]) -> Vec<String> {
    args.iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn preview_and_commit_pass_the_selections_file_and_the_review() {
    let file = Path::new(r"C:\Temp\choices.json");
    let preview = strings(&install(&game(), Path::new(r"C:\a.zip"), file, None));
    assert!(preview.contains(&r"--fomod=C:\Temp\choices.json".to_owned()));
    assert!(preview.contains(&"--dry-run".to_owned()));
    assert!(!preview.contains(&"--yes".to_owned()));
    let commit = strings(&install(&game(), Path::new(r"C:\a.zip"), file, Some("abc")));
    let review = commit
        .iter()
        .position(|arg| arg == "--review")
        .expect("review");
    assert_eq!(commit[review + 1], "abc");
    assert!(commit.contains(&"--yes".to_owned()));
    assert!(!commit.contains(&"--dry-run".to_owned()));
}

#[test]
fn direct_preview_and_commit_carry_the_link_and_the_selections_file() {
    let link = "nxm://balatro/mods/1/files/2?key=fixture&expires=9";
    let file = Path::new(r"C:\Temp\choices.json");
    let preview = strings(&direct_install(&game(), link, file, None));
    assert!(preview.contains(&link.to_owned()));
    assert!(preview.contains(&"--dry-run".to_owned()));
    assert!(preview.contains(&"--download".to_owned()));
    assert!(preview.contains(&r"--fomod=C:\Temp\choices.json".to_owned()));
    assert!(!preview.contains(&"--yes".to_owned()));
    let commit = strings(&direct_install(&game(), link, file, Some("abc")));
    assert!(commit.contains(&"--yes".to_owned()));
    assert!(!commit.contains(&"--download".to_owned()));
    assert!(!commit.contains(&"--dry-run".to_owned()));
    let review = commit
        .iter()
        .position(|arg| arg == "--review")
        .expect("review");
    assert_eq!(commit[review + 1], "abc");
}

#[test]
fn show_asks_for_null_when_the_archive_has_no_installer() {
    assert!(strings(&show(Path::new("a.zip"))).contains(&"--if-present".to_owned()));
}

#[test]
fn selections_refuse_unknown_fields_and_the_file_goes_with_the_drop() {
    let bad: Result<Selections, _> =
        serde_json::from_value(serde_json::json!({"steps": {}, "script": "x"}));
    assert!(bad.is_err());
    let selections: Selections =
        serde_json::from_value(serde_json::json!({"steps": {"Main": {"Size": ["Small"]}}}))
            .expect("selections");
    let file = SelectionsFile::write(&selections).expect("file");
    let path = file.path().to_path_buf();
    let written: Value = serde_json::from_slice(&fs::read(&path).expect("written")).expect("JSON");
    assert_eq!(written["steps"]["Main"]["Size"][0], "Small");
    drop(file);
    assert!(!path.exists());
}
