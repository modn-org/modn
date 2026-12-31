use super::commands::{emit_progress, ensure_not_cancelled};
use super::error::CommandError;
use super::nxm_links;
use super::state::{AppState, RunGuard};
use super::transfer::{Stopped, watched};
use super::update_settings::UpdateChannel;
use super::work_gate::{ClosedGate, WorkGate};
use crate::backend::{CancelToken, ProgressEvent};
use serde_json::{Value, json};
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tauri::Manager;
use tauri_plugin_updater::{Update, Updater, UpdaterExt};

const STALL: Duration = Duration::from_secs(30);
const WORK_WAIT: Duration = Duration::from_secs(5);
const WORK_POLL: Duration = Duration::from_millis(100);

struct DownloadedUpdate {
    update: Update,
    installer: Vec<u8>,
}

#[derive(Default)]
pub(crate) struct KeptUpdate(Mutex<Option<DownloadedUpdate>>);

impl KeptUpdate {
    fn take(&self) -> Option<DownloadedUpdate> {
        self.0.lock().ok()?.take()
    }

    fn keep(&self, update: DownloadedUpdate) {
        if let Ok(mut kept) = self.0.lock() {
            *kept = Some(update);
        }
    }
}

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
    let builder = app.updater_builder().pubkey(pubkey).endpoints(vec![url])?;
    if restart_keeps_arguments(std::env::args_os().skip(1)) {
        builder.build()
    } else {
        builder
            .restart_after_install(false)
            .installer_arg("/R")
            .build()
    }
}

fn restart_keeps_arguments(launch: impl Iterator<Item = OsString>) -> bool {
    let launch: Vec<String> = launch.filter_map(|arg| arg.into_string().ok()).collect();
    nxm_links::link_in(&launch).is_none()
}

async fn newest(
    updater: Updater,
    cancel: CancelToken,
    failure: &str,
) -> Result<Option<Update>, CommandError> {
    watched(
        async move { updater.check().await },
        cancel,
        Arc::default(),
        STALL,
    )
    .await
    .map_err(|stopped| stopped_error(stopped, failure))?
    .map_err(|_| CommandError::new(failure))
}

fn stopped_error(stopped: Stopped, failure: &str) -> CommandError {
    match stopped {
        Stopped::Cancelled => CommandError::cancelled(),
        Stopped::Stalled | Stopped::Failed => CommandError::new(failure),
    }
}

fn available(update: &Update, channel: UpdateChannel) -> Value {
    json!({
        "status": "available",
        "version": update.version,
        "notes": update.body.as_deref().unwrap_or_default(),
        "channel": channel.as_str(),
    })
}

fn up_to_date(app: &tauri::AppHandle, channel: UpdateChannel) -> Value {
    json!({
        "status": "up_to_date",
        "version": app.package_info().version.to_string(),
        "channel": channel.as_str(),
    })
}

pub(crate) async fn check_for_update(
    app: &tauri::AppHandle,
    state: &AppState,
) -> Result<Value, CommandError> {
    const FAILURE: &str = "UPDATE_CHECK_FAILED";
    let channel = state.update_settings().channel;
    let pubkey = match preflight(channel) {
        Ok(pubkey) => pubkey,
        Err(status) => return Ok(status),
    };
    let updater = build_updater(app, channel, pubkey).map_err(|_| CommandError::new(FAILURE))?;
    let update = newest(updater, CancelToken::new(), FAILURE).await?;
    Ok(update.map_or_else(
        || up_to_date(app, channel),
        |update| available(&update, channel),
    ))
}

pub(crate) async fn install_update(
    app: &tauri::AppHandle,
    state: &AppState,
    run: RunGuard,
    version: &str,
) -> Result<Value, CommandError> {
    const FAILURE: &str = "APP_UPDATE_FAILED";
    let channel = state.update_settings().channel;
    let pubkey = match preflight(channel) {
        Ok(pubkey) => pubkey,
        Err(status) => return Ok(status),
    };
    let updater = build_updater(app, channel, pubkey).map_err(|_| CommandError::new(FAILURE))?;
    let Some(update) = newest(updater, run.token(), FAILURE).await? else {
        return Ok(up_to_date(app, channel));
    };
    if update.version != version {
        return Ok(available(&update, channel));
    }
    if update.download_url.scheme() != "https" {
        return Err(CommandError::new(FAILURE));
    }
    let kept = app.state::<KeptUpdate>();
    let downloaded = match kept.take() {
        Some(found) if found.update.signature == update.signature => found,
        _ => download(app, &run, update).await?,
    };
    ensure_not_cancelled(&run)?;
    let directory = std::env::current_exe().map_err(|_| CommandError::new(FAILURE))?;
    let closed = match close_for_install(&state.gate, &run, &directory, WORK_WAIT).await {
        Ok(closed) => closed,
        Err(error) => {
            kept.keep(downloaded);
            return Err(error);
        }
    };
    emit_progress(app, run.run_id(), &ProgressEvent::Commit { package: None });
    let result = downloaded.update.install(&downloaded.installer);
    drop(closed);
    result.map_err(|_| CommandError::new(FAILURE))?;
    app.restart()
}

async fn download(
    app: &tauri::AppHandle,
    run: &RunGuard,
    update: Update,
) -> Result<DownloadedUpdate, CommandError> {
    const FAILURE: &str = "APP_UPDATE_FAILED";
    let received = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&received);
    let app = app.clone();
    let run_id = run.run_id().to_owned();
    let transfer = async move {
        let mut shown = None;
        let installer = update
            .download(
                |chunk, total| {
                    let chunk = u64::try_from(chunk).unwrap_or(u64::MAX);
                    let bytes = counter.fetch_add(chunk, Ordering::SeqCst) + chunk;
                    let percent = total
                        .filter(|total| *total > 0)
                        .map(|total| bytes.saturating_mul(100) / total);
                    if shown != Some(percent) {
                        shown = Some(percent);
                        let event = ProgressEvent::Download {
                            package: None,
                            bytes,
                            total,
                        };
                        emit_progress(&app, &run_id, &event);
                    }
                },
                || {},
            )
            .await;
        installer.map(|installer| DownloadedUpdate { update, installer })
    };
    watched(transfer, run.token(), received, STALL)
        .await
        .map_err(|stopped| stopped_error(stopped, FAILURE))?
        .map_err(|_| CommandError::new(FAILURE))
}

async fn close_for_install(
    gate: &Arc<WorkGate>,
    run: &RunGuard,
    executable: &Path,
    wait: Duration,
) -> Result<ClosedGate, CommandError> {
    let gate = Arc::clone(gate);
    let cancel = run.token();
    let executable = executable.to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        let deadline = Instant::now() + wait;
        let closed = loop {
            if let Some(closed) = gate.close() {
                break closed;
            }
            if cancel.is_cancelled() {
                return Err(CommandError::cancelled());
            }
            if Instant::now() >= deadline {
                return Err(CommandError::new("UPDATE_BUSY"));
            }
            thread::sleep(WORK_POLL);
        };
        if cancel.is_cancelled() {
            return Err(CommandError::cancelled());
        }
        if sibling_program_runs(&executable) {
            return Err(CommandError::new("UPDATE_PROGRAM_RUNNING"));
        }
        Ok(closed)
    })
    .await
    .map_err(|_| CommandError::backend_failed())?
}

// Windows refuses to open the file of a running program for writing.
fn sibling_program_runs(executable: &Path) -> bool {
    let Some(entries) = executable.parent().and_then(|dir| fs::read_dir(dir).ok()) else {
        return false;
    };
    let own = executable.file_name().unwrap_or_default();
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
                && !path
                    .file_name()
                    .unwrap_or_default()
                    .eq_ignore_ascii_case(own)
        })
        .any(|path| fs::File::options().write(true).open(path).is_err())
}

#[cfg(test)]
#[path = "updater_tests.rs"]
mod tests;
