use super::{SuggestionAnswer, SuggestionAnswers, SUGGESTION_ANSWERS_FILE};
use crate::manager_roots::ManagerRoots;
use std::fs;

#[test]
fn an_answer_is_remembered_per_game() {
    let data = tempfile::tempdir().expect("data");
    let roots = ManagerRoots::new(data.path(), None);
    let answers = SuggestionAnswers::new(&roots);
    assert_eq!(answers.answer("balatro").expect("empty store"), None);

    answers
        .record("balatro", "main", "essentials", SuggestionAnswer::Declined)
        .expect("record");
    let answer = answers.answer("balatro").expect("read").expect("answer");
    assert_eq!(answer.collection, "essentials");
    assert_eq!(answer.answer, SuggestionAnswer::Declined);
    assert_eq!(answers.answer("cyberpunk-2077").expect("read"), None);

    answers
        .record("balatro", "main", "essentials", SuggestionAnswer::Installed)
        .expect("replace");
    let answer = answers.answer("balatro").expect("read").expect("answer");
    assert_eq!(answer.answer, SuggestionAnswer::Installed);
}

#[test]
fn a_malformed_store_is_refused() {
    let data = tempfile::tempdir().expect("data");
    let roots = ManagerRoots::new(data.path(), None);
    let path = roots.profile().join(SUGGESTION_ANSWERS_FILE);
    fs::create_dir_all(roots.profile()).expect("profile");
    fs::write(&path, br#"{"schema_version":2,"games":{}}"#).expect("store");
    let answers = SuggestionAnswers::new(&roots);
    assert!(answers.answer("balatro").is_err());
    fs::write(&path, br#"{"schema_version":1,"games":{},"extra":1}"#).expect("store");
    assert!(answers.answer("balatro").is_err());
}
