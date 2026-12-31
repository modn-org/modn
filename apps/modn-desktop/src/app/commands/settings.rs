use super::{call_cli, run_blocking, write_cli};
use crate::app::error::CommandError;
use crate::app::state::{AppState, RunGuard};
use crate::app::update_settings::{UpdateChannel, UpdatePreferences};
use serde_json::{Value, json};
use std::ffi::OsString;
use std::sync::Arc;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

fn bucket_status_args() -> Vec<OsString> {
    vec!["bucket".into(), "status".into()]
}

fn bucket_update_args() -> Vec<OsString> {
    vec!["bucket".into(), "update".into()]
}

fn cache_show_args() -> Vec<OsString> {
    vec!["cache".into(), "show".into()]
}

fn cache_rm_unused_args() -> Vec<OsString> {
    vec!["cache".into(), "rm".into(), "--unused".into()]
}

fn nexus_auth_status_args() -> Vec<OsString> {
    vec!["auth".into(), "nexus".into(), "status".into()]
}

fn nexus_auth_login_args() -> Vec<OsString> {
    vec!["auth".into(), "nexus".into(), "login".into()]
}

fn nexus_auth_clear_args() -> Vec<OsString> {
    vec!["auth".into(), "nexus".into(), "clear".into()]
}

pub(crate) async fn bucket_status(state: &AppState) -> Result<Value, CommandError> {
    call_cli(state, bucket_status_args()).await
}

pub(crate) async fn update_main_bucket(
    app: &tauri::AppHandle,
    state: &AppState,
    run: RunGuard,
) -> Result<Value, CommandError> {
    write_cli(app, state, run, bucket_update_args()).await
}

pub(crate) async fn cache_status(state: &AppState) -> Result<Value, CommandError> {
    let raw = call_cli(state, cache_show_args()).await?;
    Ok(format_cache_status(&raw))
}

pub(crate) async fn prune_cache(
    app: &tauri::AppHandle,
    state: &AppState,
) -> Result<Value, CommandError> {
    if !confirm_cache_prune(app).await? {
        return Ok(json!({"confirmed": false}));
    }
    if state.runs.has_active() {
        return Err(CommandError::new("APP_BUSY"));
    }
    let backend = state.backend()?;
    let busy = Arc::clone(&state.busy);
    let raw = run_blocking(&busy, move || {
        backend.call_with_inactivity_timeout(&cache_rm_unused_args())
    })
    .await?;
    Ok(format_prune_result(&raw))
}

pub(crate) async fn nexus_auth_status(state: &AppState) -> Result<Value, CommandError> {
    let raw = call_cli(state, nexus_auth_status_args()).await?;
    Ok(sanitize_nexus_auth(&raw))
}

pub(crate) async fn nexus_auth_login(
    app: &tauri::AppHandle,
    state: &AppState,
    run: RunGuard,
) -> Result<Value, CommandError> {
    let raw = write_cli(app, state, run, nexus_auth_login_args()).await?;
    Ok(sanitize_nexus_auth(&raw))
}

pub(crate) async fn nexus_auth_clear(state: &AppState) -> Result<Value, CommandError> {
    let _ = call_cli(state, nexus_auth_clear_args()).await?;
    Ok(json!({"signedIn": false, "source": null}))
}

pub(crate) fn update_settings(state: &AppState, version: &str) -> Value {
    format_update_settings(state.update_settings(), version)
}

pub(crate) fn set_update_settings(
    state: &AppState,
    channel: String,
    check_on_startup: bool,
    version: &str,
) -> Result<Value, CommandError> {
    let Some(channel) = UpdateChannel::parse(&channel) else {
        return Err(CommandError::new("INVALID_ARGUMENTS"));
    };
    let next = UpdatePreferences {
        channel,
        check_on_startup,
    };
    state.set_update_settings(next)?;
    Ok(format_update_settings(next, version))
}

fn format_update_settings(preferences: UpdatePreferences, version: &str) -> Value {
    json!({
        "version": version,
        "channel": preferences.channel.as_str(),
        "checkOnStartup": preferences.check_on_startup,
    })
}

fn format_cache_status(raw: &Value) -> Value {
    let bytes = raw.get("bytes").and_then(Value::as_u64).unwrap_or(0);
    let count = raw
        .get("entries")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let unused_bytes = raw.get("unused_bytes").and_then(Value::as_u64).unwrap_or(0);
    let unused_count = raw.get("unused_count").and_then(Value::as_u64).unwrap_or(0);
    let local_bytes = raw.get("local_bytes").and_then(Value::as_u64).unwrap_or(0);
    let local_count = raw.get("local_count").and_then(Value::as_u64).unwrap_or(0);
    json!({
        "bytes": bytes,
        "count": count,
        "unusedBytes": unused_bytes,
        "unusedCount": unused_count,
        "localBytes": local_bytes,
        "localCount": local_count,
    })
}

fn format_prune_result(raw: &Value) -> Value {
    let removed_bytes = raw.get("bytes").and_then(Value::as_u64).unwrap_or(0);
    let removed_count = raw
        .get("entries")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    json!({
        "confirmed": true,
        "removedCount": removed_count,
        "removedBytes": removed_bytes,
    })
}

fn sanitize_nexus_auth(raw: &Value) -> Value {
    let signed_in = raw.get("nexus_api_key").and_then(Value::as_str) == Some("set");
    let source = if signed_in {
        match raw.get("source").and_then(Value::as_str) {
            Some("credential_store") => Some("credential_store"),
            Some("MODN_NEXUS_API_KEY") => Some("environment"),
            _ => None,
        }
    } else {
        None
    };
    json!({
        "signedIn": signed_in,
        "source": source,
    })
}

async fn confirm_cache_prune(app: &tauri::AppHandle) -> Result<bool, CommandError> {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .message(
                "Remove unused cached archives? Installed mods stay intact. Modn keeps an archive that an undo needs and that it cannot download again. Another undo may need a new download.",
            )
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
    use super::{
        UpdatePreferences, format_cache_status, format_prune_result, format_update_settings,
        sanitize_nexus_auth,
    };
    use serde_json::json;

    #[test]
    fn nexus_auth_sanitizer_never_forwards_api_keys_or_unknown_fields() {
        let hostile = json!({
            "nexus_api_key": "set",
            "source": "credential_store",
            "api_key": "SUPER-SECRET-NEXUS-KEY-12345",
            "token": "ANOTHER-SECRET"
        });
        let safe = sanitize_nexus_auth(&hostile);
        assert_eq!(
            safe,
            json!({"signedIn": true, "source": "credential_store"})
        );
        let serialized = serde_json::to_string(&safe).expect("json");
        assert!(!serialized.contains("SUPER-SECRET-NEXUS-KEY-12345"));
        assert!(!serialized.contains("ANOTHER-SECRET"));

        assert_eq!(
            sanitize_nexus_auth(&json!({"nexus_api_key": "set", "source": "MODN_NEXUS_API_KEY"})),
            json!({"signedIn": true, "source": "environment"})
        );
        assert_eq!(
            sanitize_nexus_auth(&json!({"nexus_api_key": "not_set"})),
            json!({"signedIn": false, "source": null})
        );
        assert_eq!(
            sanitize_nexus_auth(
                &json!({"nexus_api_key": "SUPER-SECRET-KEY", "source": "SUPER-SECRET-KEY"})
            ),
            json!({"signedIn": false, "source": null})
        );
    }

    #[test]
    fn update_settings_report_the_runtime_version() {
        let value = format_update_settings(UpdatePreferences::default(), "0.12.0-nightly.1");
        assert_eq!(value["version"], "0.12.0-nightly.1");
        assert_eq!(value["channel"], "stable");
        assert_eq!(value["checkOnStartup"], true);
    }

    #[test]
    fn cache_formatters_expose_counts_and_bytes_without_paths() {
        let raw = json!({
            "cache": "C:\\Users\\secret\\cache",
            "bytes": 4096,
            "entries": [{"mod_id": "a"}, {"mod_id": "b"}],
            "unused_bytes": 1024,
            "unused_count": 1,
            "local_bytes": 512,
            "local_count": 1
        });
        let summary = format_cache_status(&raw);
        assert_eq!(
            summary,
            json!({
                "bytes": 4096, "count": 2, "unusedBytes": 1024, "unusedCount": 1,
                "localBytes": 512, "localCount": 1
            })
        );
        assert!(!summary.to_string().contains("secret"));

        let pruned = format_prune_result(&json!({
            "bytes": 1024,
            "entries": [{"mod_id": "b"}],
            "removed": true
        }));
        assert_eq!(
            pruned,
            json!({"confirmed": true, "removedCount": 1, "removedBytes": 1024})
        );
    }
}
