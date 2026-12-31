use super::args::profile as args;
use super::run_blocking;
use crate::app::error::CommandError;
use crate::app::state::AppState;
use crate::backend::Game;
use serde_json::Value;
use std::ffi::OsString;
use std::sync::Arc;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

pub(crate) async fn enable_mod(
    state: &AppState,
    game: Game,
    package_id: &str,
) -> Result<Value, CommandError> {
    call(state, args::enable_mod(&game, package_id)?).await
}

pub(crate) async fn plan_switch(
    state: &AppState,
    game: Game,
    name: &str,
) -> Result<Value, CommandError> {
    call(state, args::plan_profile_switch(&game, name)?).await
}

pub(crate) async fn disable_mod(
    app: &tauri::AppHandle,
    state: &AppState,
    game: Game,
    package_id: &str,
    name: String,
) -> Result<Option<Value>, CommandError> {
    let args = args::disable_mod(&game, package_id)?;
    let plan = call(state, args::plan_disable(&game, package_id)?).await?;
    if cannot_return(&plan) && !confirm(app, disable_question(&name)).await? {
        return Ok(None);
    }
    call(state, args).await.map(Some)
}

fn cannot_return(plan: &Value) -> bool {
    plan["unrestorable"]
        .as_array()
        .is_some_and(|packages| !packages.is_empty())
}

fn disable_question(name: &str) -> String {
    format!(
        "Disable {name}? Modn has no copy of its archive, so it cannot enable the mod again. To use the mod again, uninstall it and then install it again."
    )
}

pub(crate) async fn repair_mod(
    app: &tauri::AppHandle,
    state: &AppState,
    game: Game,
    package_id: &str,
    name: String,
) -> Result<Option<Value>, CommandError> {
    let plan = call(state, args::plan_repair(&game, package_id)?).await?;
    let changed = changed_files(&plan);
    if changed > 0 && !confirm(app, repair_question(&name, changed)).await? {
        return Ok(None);
    }
    let args = args::repair_mod(&game, package_id, changed)?;
    call(state, args).await.map(Some)
}

fn changed_files(plan: &Value) -> usize {
    plan["changes"].as_array().map_or(0, |changes| {
        changes
            .iter()
            .filter(|change| change["action"] == "replace")
            .count()
    })
}

fn repair_question(name: &str, changed: usize) -> String {
    let files = match changed {
        1 => "1 file".to_owned(),
        count => format!("{count} files"),
    };
    format!(
        "Repair {name}? {files} changed after Modn wrote the mod. Modn replaces these files with the ones from the archive, and the changes are lost."
    )
}

pub(crate) async fn call(state: &AppState, args: Vec<OsString>) -> Result<Value, CommandError> {
    let backend = state.backend()?;
    let busy = Arc::clone(&state.busy);
    run_blocking(&busy, move || backend.call_with_inactivity_timeout(&args)).await
}

pub(crate) async fn delete_profile(
    app: &tauri::AppHandle,
    state: &AppState,
    game: Game,
    name: String,
) -> Result<Option<Value>, CommandError> {
    let args = args::delete_profile(&game, &name)?;
    let question = format!(
        "Delete the profile {name}? Modn also forgets each mod that no other profile has. The files in the game do not change."
    );
    if !confirm(app, question).await? {
        return Ok(None);
    }
    super::call_cli(state, args).await.map(Some)
}

async fn confirm(app: &tauri::AppHandle, question: String) -> Result<bool, CommandError> {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .message(question)
            .title("Modn")
            .kind(MessageDialogKind::Warning)
            .buttons(MessageDialogButtons::YesNo)
            .blocking_show()
    })
    .await
    .map_err(|_| CommandError::backend_failed())
}

#[cfg(test)]
mod tests {
    use super::{cannot_return, changed_files, repair_question};
    use serde_json::json;

    #[test]
    fn only_a_plan_that_names_a_lost_mod_asks_first() {
        assert!(cannot_return(&json!({"unrestorable": ["txn-1"]})));
        assert!(!cannot_return(&json!({"unrestorable": []})));
    }

    #[test]
    fn a_repair_counts_and_names_only_the_changed_files() {
        let changed = |actions: &[&str]| {
            let changes: Vec<_> = actions.iter().map(|name| json!({"action": name})).collect();
            changed_files(&json!({"changes": changes}))
        };
        assert_eq!(changed(&[]), 0);
        assert_eq!(changed(&["create", "create"]), 0);
        assert_eq!(changed(&["create", "replace"]), 1);
        assert_eq!(changed(&["replace", "replace"]), 2);
        let one = repair_question("Alpha", 1);
        assert!(one.starts_with("Repair Alpha? 1 file changed"), "{one}");
        let two = repair_question("Alpha", 2);
        assert!(two.contains("2 files changed"), "{two}");
    }
}
