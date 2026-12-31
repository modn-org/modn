use super::args::online::{self as args, OnlineChange};
use super::library::download_images;
use super::{Approvals, ensure_not_cancelled, run_blocking, run_write};
use crate::app::error::CommandError;
use crate::app::state::{AppState, RunGuard};
use crate::backend::Game;
use serde_json::Value;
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

pub(crate) struct Wanted {
    pub(crate) game: Game,
    pub(crate) package: String,
    pub(crate) change: OnlineChange,
    pub(crate) approvals: Approvals,
}

pub(crate) async fn change(
    app: &tauri::AppHandle,
    state: &AppState,
    run: RunGuard,
    wanted: Wanted,
    displayed: String,
) -> Result<Value, CommandError> {
    let Wanted {
        game,
        package,
        change,
        approvals,
    } = wanted;
    let mut identity = displayed;
    if !approvals.allow_executables.is_empty() {
        let plain = args::review(&game, change, &package, &[])?;
        let approved = args::review(&game, change, &package, &approvals.allow_executables)?;
        let backend = state.backend()?;
        let reviews = run_blocking(&state.busy, move || {
            let plain = backend.call_with_inactivity_timeout(&plain)?;
            backend
                .call_with_inactivity_timeout(&approved)
                .map(|approved| (plain, approved))
        })
        .await?;
        ensure_not_cancelled(&run)?;
        identity = approved_identity(&reviews.0, &reviews.1, &identity)?;
    }
    let commit = args::commit(
        &game,
        change,
        &package,
        approvals.allow_native_injector,
        &approvals.allow_executables,
        &identity,
    )?;
    run_write(app, state, run, commit).await
}

fn approved_identity(
    plain: &Value,
    approved: &Value,
    displayed: &str,
) -> Result<String, CommandError> {
    let identity = |review: &Value| review["review_identity"].as_str().map(str::to_owned);
    if identity(plain).as_deref() != Some(displayed) {
        return Err(CommandError::plan_changed());
    }
    if approved["reviewable"] != true {
        return Err(CommandError::plan_blocked());
    }
    identity(approved).ok_or_else(CommandError::plan_blocked)
}

#[cfg(test)]
mod tests {
    use super::approved_identity;
    use serde_json::json;

    #[test]
    fn approved_programs_need_the_displayed_review_and_an_open_plan() {
        let plain = json!({"review_identity": "a", "reviewable": false});
        let approved = json!({"review_identity": "b", "reviewable": true});
        let code = |plain, approved, displayed| {
            approved_identity(plain, approved, displayed).map_err(|error| error.code().to_owned())
        };
        assert_eq!(code(&plain, &approved, "a"), Ok("b".to_owned()));
        assert_eq!(code(&plain, &approved, "c"), Err("PLAN_STALE".to_owned()));
        assert_eq!(code(&plain, &plain, "a"), Err("PLAN_BLOCKED".to_owned()));
        let gone = json!({"reviewable": true});
        assert_eq!(code(&plain, &gone, "a"), Err("PLAN_BLOCKED".to_owned()));
        assert_eq!(code(&gone, &approved, ""), Err("PLAN_STALE".to_owned()));
    }
}
