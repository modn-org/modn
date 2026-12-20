use super::*;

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
