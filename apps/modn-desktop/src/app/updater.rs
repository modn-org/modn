use super::error::CommandError;
use super::state::AppState;
use super::update_settings::UpdateChannel;
use serde_json::{Value, json};
use std::path::Path;
use tauri_plugin_updater::{Updater, UpdaterExt};

impl UpdateChannel {
    pub(crate) const fn endpoint(self) -> &'static str {
        match self {
            Self::Stable => "https://github.com/modn-org/modn/releases/latest/download/latest.json",
            Self::Nightly => {
                "https://github.com/modn-org/modn/releases/download/nightly/latest.json"
            }
        }
    }
}

fn normalize_pubkey(value: Option<&'static str>) -> Option<&'static str> {
    value.map(str::trim).filter(|key| !key.is_empty())
}

fn configured_pubkey() -> Option<&'static str> {
    normalize_pubkey(option_env!("MODN_UPDATER_PUBKEY"))
}

fn is_installed_build_at(executable: &Path, debug_build: bool) -> bool {
    !debug_build
        && executable
            .parent()
            .is_some_and(|directory| directory.join("uninstall.exe").is_file())
}

fn is_installed_build() -> bool {
    std::env::current_exe().is_ok_and(|exe| is_installed_build_at(&exe, cfg!(debug_assertions)))
}

fn unavailable(reason: &str, channel: UpdateChannel) -> Value {
    json!({
        "status": "unavailable",
        "reason": reason,
        "channel": channel.as_str(),
    })
}

fn preflight(channel: UpdateChannel) -> Result<&'static str, Value> {
    let Some(pubkey) = configured_pubkey() else {
        return Err(unavailable("unsigned_build", channel));
    };
    if !is_installed_build() {
        return Err(unavailable("dev_or_portable", channel));
    }
    Ok(pubkey)
}

fn build_updater(
    app: &tauri::AppHandle,
    channel: UpdateChannel,
    pubkey: &str,
) -> tauri_plugin_updater::Result<Updater> {
    let url = tauri::Url::parse(channel.endpoint())?;
    app.updater_builder()
        .pubkey(pubkey)
        .endpoints(vec![url])?
        .build()
}

fn ensure_not_busy(state: &AppState) -> Result<(), CommandError> {
    if state.has_active_work() {
        return Err(CommandError::new("UPDATE_BUSY"));
    }
    Ok(())
}

pub(crate) async fn check_for_update(
    app: &tauri::AppHandle,
    state: &AppState,
) -> Result<Value, CommandError> {
    let channel = state.update_settings().channel;
    let pubkey = match preflight(channel) {
        Ok(pubkey) => pubkey,
        Err(status) => return Ok(status),
    };
    let updater = build_updater(app, channel, pubkey)
        .map_err(|_| CommandError::new("UPDATE_CHECK_FAILED"))?;
    match updater.check().await {
        Ok(Some(update)) => Ok(json!({
            "status": "available",
            "version": update.version,
            "notes": update.body.unwrap_or_default(),
            "channel": channel.as_str(),
        })),
        Ok(None) => Ok(json!({
            "status": "up_to_date",
            "version": app.package_info().version.to_string(),
            "channel": channel.as_str(),
        })),
        Err(_) => Err(CommandError::new("UPDATE_CHECK_FAILED")),
    }
}

pub(crate) async fn install_update(
    app: &tauri::AppHandle,
    state: &AppState,
) -> Result<Value, CommandError> {
    ensure_not_busy(state)?;
    let _busy = state.busy.begin();
    let channel = state.update_settings().channel;
    let pubkey = match preflight(channel) {
        Ok(pubkey) => pubkey,
        Err(status) => return Ok(status),
    };
    let updater =
        build_updater(app, channel, pubkey).map_err(|_| CommandError::new("APP_UPDATE_FAILED"))?;
    let Some(update) = updater
        .check()
        .await
        .map_err(|_| CommandError::new("APP_UPDATE_FAILED"))?
    else {
        return Ok(json!({
            "status": "up_to_date",
            "version": app.package_info().version.to_string(),
            "channel": channel.as_str(),
        }));
    };
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|_| CommandError::new("APP_UPDATE_FAILED"))?;
    app.restart()
}

#[cfg(test)]
mod tests {
    use super::{UpdateChannel, ensure_not_busy};
    use super::{is_installed_build_at, normalize_pubkey, preflight, unavailable};
    use crate::app::appearance::Appearance;
    use crate::app::auto_images::AutoImages;
    use crate::app::state::AppState;
    use serde_json::json;
    use std::fs;
    use std::path::PathBuf;

    #[test]
    fn channel_endpoints_point_at_the_release_manifests() {
        assert_eq!(
            UpdateChannel::Stable.endpoint(),
            "https://github.com/modn-org/modn/releases/latest/download/latest.json"
        );
        assert_eq!(
            UpdateChannel::Nightly.endpoint(),
            "https://github.com/modn-org/modn/releases/download/nightly/latest.json"
        );
    }

    #[test]
    fn pubkey_resolution_trims_and_rejects_empty_values() {
        assert_eq!(normalize_pubkey(None), None);
        assert_eq!(normalize_pubkey(Some("")), None);
        assert_eq!(normalize_pubkey(Some(" \n\t ")), None);
        assert_eq!(
            normalize_pubkey(Some("  RWQ-test-key \n")),
            Some("RWQ-test-key")
        );
    }

    #[test]
    fn installed_build_requires_a_release_build_and_a_sibling_uninstaller() {
        let directory = temp_directory("eligibility");
        let executable = directory.join("Modn.exe");
        assert!(!is_installed_build_at(&executable, false));
        assert!(!is_installed_build_at(&executable, true));

        fs::write(directory.join("uninstall.exe"), b"stub").expect("write uninstaller");
        assert!(is_installed_build_at(&executable, false));
        assert!(!is_installed_build_at(&executable, true));

        let _ = fs::remove_dir_all(&directory);
    }

    #[test]
    fn unavailable_status_keeps_the_channel_and_reason() {
        assert_eq!(
            unavailable("unsigned_build", UpdateChannel::Stable),
            json!({
                "status": "unavailable",
                "reason": "unsigned_build",
                "channel": "stable",
            })
        );
        assert_eq!(
            unavailable("dev_or_portable", UpdateChannel::Nightly),
            json!({
                "status": "unavailable",
                "reason": "dev_or_portable",
                "channel": "nightly",
            })
        );
    }

    #[test]
    fn preflight_reports_ineligible_builds_without_network_access() {
        let status = preflight(UpdateChannel::Stable).expect_err("test builds cannot self-update");
        assert_eq!(status["status"], "unavailable");
        assert_eq!(status["channel"], "stable");
        let reason = status["reason"].as_str().expect("reason");
        assert!(
            reason == "unsigned_build" || reason == "dev_or_portable",
            "unexpected reason {reason}"
        );
    }

    #[test]
    fn install_update_refuses_while_work_is_active() {
        let state = AppState::new(None, false, Appearance::load(None), AutoImages::load(None));
        assert!(ensure_not_busy(&state).is_ok());

        let run = state.runs.start("run-1").expect("start a run");
        let error = ensure_not_busy(&state).expect_err("active run blocks update install");
        assert_eq!(error.code(), "UPDATE_BUSY");
        drop(run);
        assert!(ensure_not_busy(&state).is_ok());

        let busy = state.busy.begin();
        let error = ensure_not_busy(&state).expect_err("busy guard blocks update install");
        assert_eq!(error.code(), "UPDATE_BUSY");
        drop(busy);
        assert!(ensure_not_busy(&state).is_ok());
    }

    fn temp_directory(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "modn-desktop-updater-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir(&path).expect("create temp directory");
        path
    }
}
