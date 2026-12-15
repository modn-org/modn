//! Webview commands for clicked `nxm://` links (#247). Each takes an opaque
//! handle; the link and its key stay in Rust.

use super::args;
use super::fomod;
use super::run_blocking;
use crate::app::error::CommandError;
use crate::app::nxm_handler::{Action, Handler, command_line};
use crate::app::state::AppState;
use crate::backend::{Game, PlanDocument};
use serde_json::Value;
use std::ffi::OsString;
use std::path::PathBuf;

/// The handles of links that arrived since the webview last asked.
pub(crate) fn take_nxm_links(state: &AppState) -> Vec<String> {
    state.nxm.take_unseen()
}

/// The catalog releases that the link behind `handle` downloads. The
/// result names the Nexus mod and file, never the key or the expiry.
pub(crate) async fn resolve_nxm(state: &AppState, handle: String) -> Result<Value, CommandError> {
    let link = state
        .nxm
        .link(&handle)
        .ok_or_else(CommandError::nxm_expired)?;
    let backend = state.backend()?;
    let args: Vec<OsString> = vec!["nxm".into(), "resolve".into(), link.into()];
    let mut value = run_blocking(&state.busy, move || backend.call(&args)).await?;
    if let Value::Object(object) = &mut value {
        object.insert("handle".to_owned(), Value::String(handle));
    }
    Ok(value)
}

/// The direct-install plan of the link behind `handle` on `game`, with the
/// FOMOD installer schema of the downloaded archive when it has one. The
/// archive path stays in Rust; the plan and schema name no link secret.
pub(crate) async fn plan_nxm_direct(
    state: &AppState,
    handle: String,
    game: Game,
) -> Result<Value, CommandError> {
    let link = state
        .nxm
        .link(&handle)
        .ok_or_else(CommandError::nxm_expired)?;
    let file = state.nxm.file(&handle);
    let backend = state.backend()?;
    let dry_run = args::nxm_direct_dry_run(&game, &link, false, &[])?;
    let file_for_plan = file.clone();
    let (plan, schema) = run_blocking(
        &state.busy,
        move || -> anyhow::Result<(PlanDocument, Value)> {
            let plan = PlanDocument::decode(backend.call(&dry_run)?)?;
            let schema = match file_for_plan {
                Some((_, mod_id, file_id)) => {
                    let cache = backend.call(&args::cache_show(mod_id))?;
                    match cached_archive(&cache, mod_id, file_id, &plan.archive_blake3) {
                        Some(archive) => backend.call(&fomod::show(&archive))?,
                        None => Value::Null,
                    }
                }
                None => Value::Null,
            };
            Ok((plan, schema))
        },
    )
    .await?;
    state.nxm.note_review(&handle, &plan.review_identity);
    let mut value = serde_json::to_value(&plan)
        .map_err(|error| CommandError::from(anyhow::Error::from(error)))?;
    if let Value::Object(object) = &mut value {
        object.insert("handle".to_owned(), Value::String(handle));
        object.insert("fomod".to_owned(), schema);
        if let Some((domain, mod_id, file_id)) = file {
            object.insert("game_domain".to_owned(), Value::String(domain));
            object.insert("mod_id".to_owned(), serde_json::json!(mod_id));
            object.insert("file_id".to_owned(), serde_json::json!(file_id));
        }
    }
    Ok(value)
}

fn cached_archive(cache: &Value, mod_id: u64, file_id: u64, blake3: &str) -> Option<PathBuf> {
    let marker = format!("nexus-v2-{mod_id}-{file_id}-blake3-{blake3}");
    let entries = cache.get("entries")?.as_array()?;
    entries.iter().find_map(|entry| {
        if entry.get("retired").and_then(Value::as_bool) == Some(true) {
            return None;
        }
        let path = entry.get("path")?.as_str()?;
        let name = PathBuf::from(path)
            .file_name()?
            .to_string_lossy()
            .into_owned();
        name.contains(&marker).then(|| PathBuf::from(path))
    })
}

/// Forget the link behind `handle`.
pub(crate) fn dismiss_nxm(state: &AppState, handle: String) {
    state.nxm.remove(&handle);
}

/// Who opens `nxm://` links: `modn`, `other_program` or `unset`.
pub(crate) fn nxm_handler_status() -> Result<Value, CommandError> {
    Ok(serde_json::json!({"handler": Handler::current_user().status()}))
}

/// Make Modn the per-user `nxm://` handler, or give the scheme back to the
/// previous handler.
pub(crate) fn set_nxm_handler(state: &AppState, register: bool) -> Result<Value, CommandError> {
    let (action, command) = if register {
        let exe = std::env::current_exe().map_err(anyhow::Error::from)?;
        (Action::Register, command_line(&exe, &state.backend()?)?)
    } else {
        (Action::Unregister, String::new())
    };
    let handler = Handler::current_user();
    let outcome = handler.apply(action, &command)?;
    Ok(serde_json::json!({"message": outcome.message(), "handler": handler.status()}))
}

/// The `--nxm` arguments for an install that uses the link behind `handle`.
pub(super) fn install_args(
    state: &AppState,
    handle: Option<&str>,
) -> Result<Vec<OsString>, CommandError> {
    let Some(handle) = handle else {
        return Ok(Vec::new());
    };
    let link = state
        .nxm
        .link(handle)
        .ok_or_else(CommandError::nxm_expired)?;
    Ok(vec!["--nxm".into(), link.into()])
}
#[cfg(test)]
mod tests {
    use super::cached_archive;
    use serde_json::json;

    #[test]
    fn the_cached_archive_matches_one_mod_file_and_digest() {
        let digest = "a".repeat(64);
        let cache = json!({
            "entries": [
                {
                    "path": format!(r"C:\cache\other#1#v1#nexus-v2-1-2-blake3-{digest}.zip"),
                    "retired": false
                },
                {
                    "path": format!(r"C:\cache\game#6945#2.0#nexus-v2-6945-222-blake3-{digest}.zip"),
                    "retired": false
                },
                {
                    "path": format!(r"C:\cache\game#6945#1.0#nexus-v2-6945-222-blake3-{}.zip", "b".repeat(64)),
                    "retired": false
                }
            ]
        });
        assert_eq!(
            cached_archive(&cache, 6945, 222, &digest)
                .expect("entry")
                .to_string_lossy(),
            format!(r"C:\cache\game#6945#2.0#nexus-v2-6945-222-blake3-{digest}.zip")
        );
        assert_eq!(cached_archive(&cache, 6945, 999, &digest), None);
        assert_eq!(cached_archive(&json!({}), 6945, 222, &digest), None);
    }
}
