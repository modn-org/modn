use super::args::game_relative;
use super::args::online::{self as args, OnlineChange};
use super::library::download_images;
use super::run_step;
use crate::app::error::CommandError;
use crate::app::state::{AppState, RunGuard};
use crate::backend::Game;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::ffi::OsString;

pub(crate) async fn ask(state: &AppState, args: Vec<OsString>) -> Result<Value, CommandError> {
    let backend = state.backend()?;
    tauri::async_runtime::spawn_blocking(move || backend.call_with_inactivity_timeout(&args))
        .await
        .map_err(|_| CommandError::backend_failed())?
        .map_err(CommandError::from)
}

pub(crate) async fn load_images(
    state: &AppState,
    game_id: &str,
    urls: &[String],
    batch_id: &str,
) -> Result<Value, CommandError> {
    let args = args::images(game_id, urls)?;
    if !state.auto_images() {
        return Ok(Value::Array(Vec::new()));
    }
    let answer = download_images(state, args, batch_id).await?;
    state.media.accept_online(&answer)
}

pub(crate) async fn review(
    app: &tauri::AppHandle,
    state: &AppState,
    run: RunGuard,
    game: Game,
    package: &str,
    change: OnlineChange,
) -> Result<Value, CommandError> {
    let plain = run_step(app, state, &run, args::review(&game, change, package, &[])?).await?;
    let programs = programs(&plain);
    if programs.is_empty() {
        return Ok(plain);
    }
    let args = args::review(&game, change, package, &programs)?;
    let mut allowed = run_step(app, state, &run, args).await?;
    if let Some(report) = allowed.as_object_mut() {
        report.insert("executables".into(), json!(programs));
    }
    Ok(allowed)
}

fn programs(report: &Value) -> Vec<String> {
    let packages = report["packages"].as_array().into_iter().flatten();
    packages
        .filter_map(|package| package["plan"]["blockers"].as_array())
        .flatten()
        .filter_map(|blocker| blocker["executable"].as_str())
        .filter(|path| game_relative(path))
        .map(str::to_owned)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::programs;
    use serde_json::{Value, json};

    #[test]
    fn a_review_asks_about_each_program_of_all_mods_once() {
        let package = |blockers: Value| json!({"plan": {"blockers": blockers}});
        let program = |path: &str| json!({"code": "EXECUTABLE_PAYLOAD", "executable": path});
        let report = json!({"packages": [
            package(json!([program("b.exe"), {"code": "EXISTING_FILE", "executable": null}])),
            package(json!([program("a.exe"), program("b.exe"), program("../c.exe")])),
            {"package": "Team/Boats"},
        ]});
        assert_eq!(programs(&report), ["a.exe", "b.exe"]);
        assert!(programs(&json!({"unready": {}, "packages": []})).is_empty());
    }
}
