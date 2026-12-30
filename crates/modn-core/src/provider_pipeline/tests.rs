use super::same_files;
use crate::planning::InstallPlan;
use serde_json::json;

fn plan(source: &str, folder: Option<&str>) -> InstallPlan {
    serde_json::from_value(json!({
        "archive_blake3": "digest",
        "game_installation": "game",
        "status": "reviewable",
        "metadata_only": true,
        "operations": [{
            "source": source,
            "destination": "mods/tool/a.dll",
            "bytes": 1,
            "kind": "file-copy",
            "owned_directory": folder,
            "root": "game",
        }],
        "blockers": [],
        "skipped_generated_files": [],
        "overrides": [],
    }))
    .expect("plan")
}

#[test]
fn a_plan_with_another_file_or_exclusive_folder_is_not_the_reviewed_one() {
    let reviewed = plan("a.dll", Some("mods/tool"));
    assert!(same_files(&reviewed, &reviewed.clone()));
    assert!(!same_files(&reviewed, &plan("b.dll", Some("mods/tool"))));
    assert!(!same_files(&reviewed, &plan("a.dll", None)));
}
