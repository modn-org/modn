//! One-click adoption: record ownership of a manual install from the
//! verified catalog release of the mod, without the original archive.

use super::args::{selected, valid_id, with_path};
use super::{ensure_not_cancelled, installation, run_blocking, run_write};
use crate::app::error::{CommandError, plan_blocked};
use crate::app::state::AppState;
use crate::backend::Game;
use serde_json::Value;
use std::ffi::OsString;

/// Preview the adoption of `mod_id` from its catalog release, then commit it
/// when the preview has no blockers. Game files never change.
#[tauri::command]
pub(crate) async fn adopt_catalog(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    game_id: String,
    path: String,
    mod_id: String,
    run_id: String,
) -> Result<Value, CommandError> {
    let run = state.runs.start(&run_id)?;
    let backend = state.backend()?;
    let game = installation(game_id, path);
    if !valid_id(&mod_id) {
        return Err(CommandError::invalid_id());
    }
    let preview = adopt(&game, &mod_id, false);
    let plan = run_blocking(&state.busy, move || backend.call(&preview)).await?;
    ensure_not_cancelled(&run)?;
    if !adoptable(&plan) {
        return Err(plan_blocked().into());
    }
    let commit = adopt(&game, &mod_id, true);
    run_write(&app, &state, run, commit).await
}

/// `adopt --catalog <mod> --dry-run`, or the acknowledged commit.
fn adopt(game: &Game, mod_id: &str, commit: bool) -> Vec<OsString> {
    let mut args = selected(game);
    args.extend(["adopt".into(), "--catalog".into(), mod_id.into()]);
    if commit {
        args.extend(["--acknowledge".into(), "--yes".into()]);
    } else {
        args.push("--dry-run".into());
    }
    with_path(args, &game.path)
}

/// Whether the adoption preview has no blockers. The commit still checks
/// every file's size and BLAKE3 digest before it records ownership.
fn adoptable(preview: &Value) -> bool {
    let no_blockers = preview
        .pointer("/plan/blockers")
        .and_then(Value::as_array)
        .is_some_and(Vec::is_empty);
    let status = preview.get("status").and_then(Value::as_str);
    no_blockers && status == Some("verification_required")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;

    fn strings(args: &[OsString]) -> Vec<String> {
        args.iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn preview_never_acknowledges_and_commit_needs_both_approvals() {
        let game = Game {
            game_id: "cyberpunk-2077".to_owned(),
            path: PathBuf::from(r"C:\Game"),
        };
        let preview = strings(&adopt(&game, "manual-pack", false));
        assert!(preview.contains(&"--dry-run".to_owned()));
        assert!(!preview.contains(&"--yes".to_owned()));
        assert!(!preview.contains(&"--acknowledge".to_owned()));
        let commit = strings(&adopt(&game, "manual-pack", true));
        assert!(commit.contains(&"--acknowledge".to_owned()));
        assert!(commit.contains(&"--yes".to_owned()));
        let catalog = commit
            .iter()
            .position(|arg| arg == "--catalog")
            .expect("catalog");
        assert_eq!(commit[catalog + 1], "manual-pack");
    }

    #[test]
    fn a_blocked_preview_is_not_adoptable() {
        let ready = json!({"status": "verification_required", "plan": {"blockers": []}});
        assert!(adoptable(&ready));
        let blocked = json!({"status": "blocked", "plan": {"blockers": [{"code": "X"}]}});
        assert!(!adoptable(&blocked));
        assert!(!adoptable(&json!({"status": "verification_required"})));
    }
}
