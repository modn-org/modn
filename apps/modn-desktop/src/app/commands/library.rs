use super::args::CatalogMod;
use super::{args, run_blocking};
use crate::app::error::CommandError;
use crate::app::state::AppState;
use crate::backend::Game;
use serde_json::{Value, json};
use std::ffi::OsString;
use std::sync::Arc;
use tauri_plugin_dialog::DialogExt;

pub(crate) async fn catalog(
    state: &AppState,
    game_id: String,
    query: Option<String>,
) -> Result<Value, CommandError> {
    let backend = state.backend()?;
    let busy = Arc::clone(&state.busy);
    let query = query
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let args = args::catalog(&game_id, query.as_deref());
    run_blocking(&busy, move || backend.call(&args)).await
}

pub(crate) async fn load_media(
    state: &AppState,
    args: Vec<OsString>,
) -> Result<Value, CommandError> {
    let backend = state.backend()?;
    let busy = Arc::clone(&state.busy);
    let answer = run_blocking(&busy, move || backend.call(&args)).await?;
    state.media.accept(&answer)
}

pub(crate) async fn load_thumbnails(
    state: &AppState,
    game_id: String,
    mods: Vec<CatalogMod>,
    batch_id: String,
) -> Result<Value, CommandError> {
    let args = args::thumbnails(&game_id, &mods)?;
    if !state.auto_images() {
        return Ok(Value::Array(Vec::new()));
    }
    let answer = download_images(state, args, &batch_id).await?;
    state.media.accept_thumbnails(&answer)
}

pub(crate) async fn load_collection_image(
    state: &AppState,
    args: Vec<OsString>,
    batch_id: String,
) -> Result<Value, CommandError> {
    let answer = download_images(state, args, &batch_id).await?;
    state.media.accept(&answer)
}

pub(super) async fn download_images(
    state: &AppState,
    args: Vec<OsString>,
    batch_id: &str,
) -> Result<Value, CommandError> {
    let backend = state.backend()?;
    let batch = state.thumbnail_runs.start(batch_id)?;
    let cancel = batch.token();
    let answer = tauri::async_runtime::spawn_blocking(move || {
        backend.call_with_progress(&args, &cancel, &mut |_| {})
    })
    .await
    .map_err(|_| CommandError::backend_failed())??;
    Ok(answer)
}

pub(crate) async fn diagnostics(state: &AppState) -> Result<String, CommandError> {
    doctor_report(state, args::diagnostics()).await
}

pub(crate) async fn check_health(state: &AppState, game: &Game) -> Result<Value, CommandError> {
    let backend = state.backend()?;
    let args = args::doctor(game);
    let report =
        tauri::async_runtime::spawn_blocking(move || backend.call_with_inactivity_timeout(&args))
            .await
            .map_err(|_| CommandError::backend_failed())??;
    findings_of(report)
}

fn findings_of(mut report: Value) -> Result<Value, CommandError> {
    match report["findings"].take() {
        Value::Array(findings) => Ok(json!({
            "findings": findings,
            "profile": report["profile"]["name"].take(),
        })),
        _ => Err(CommandError::backend_failed()),
    }
}

pub(crate) async fn copy_diagnostics(
    state: &AppState,
    game: Option<&Game>,
) -> Result<(), CommandError> {
    let report = doctor_report(state, game.map_or_else(args::diagnostics, args::doctor)).await?;
    write_clipboard(&report, destination)
}

pub(crate) fn open_log_folder(state: &AppState) -> Result<(), CommandError> {
    let backend = state.backend()?;
    reveal(&modn_cli_protocol::diagnostics_log::path(&backend.state))
        .map_err(|()| CommandError::log_open_failed())
}

#[cfg(feature = "verification")]
fn reveal(log: &std::path::Path) -> Result<(), ()> {
    file_sink(
        std::env::var_os("MODN_VERIFY_OPEN_FILE"),
        &log.parent().ok_or(())?.to_string_lossy(),
    )
}

#[cfg(not(feature = "verification"))]
fn reveal(log: &std::path::Path) -> Result<(), ()> {
    let folder = log.parent().ok_or(())?;
    std::process::Command::new("explorer.exe")
        .arg(folder)
        .spawn()
        .map(drop)
        .map_err(drop)
}

fn write_clipboard(
    text: &str,
    write: impl FnOnce(&str) -> Result<(), ()>,
) -> Result<(), CommandError> {
    write(text).map_err(|()| CommandError::clipboard_failed())
}

#[cfg(feature = "verification")]
fn destination(text: &str) -> Result<(), ()> {
    file_sink(std::env::var_os("MODN_VERIFY_CLIPBOARD_FILE"), text)
}

#[cfg(feature = "verification")]
pub(super) fn file_sink(path: Option<std::ffi::OsString>, text: &str) -> Result<(), ()> {
    let path = path.filter(|value| !value.is_empty()).ok_or(())?;
    std::fs::write(path, text).map_err(|_| ())
}

// Verification builds write the clipboard text to a file instead; this keeps
// Cargo's unused_dependencies lint quiet for `--all-features` builds.
#[cfg(feature = "verification")]
use clipboard_win as _;

#[cfg(not(feature = "verification"))]
fn destination(text: &str) -> Result<(), ()> {
    system_clipboard(text)
}

#[cfg(not(feature = "verification"))]
fn system_clipboard(text: &str) -> Result<(), ()> {
    clipboard_win::set_clipboard_string(text).map_err(|_| ())
}

async fn doctor_report(state: &AppState, args: Vec<OsString>) -> Result<String, CommandError> {
    let backend = state.backend()?;
    let busy = Arc::clone(&state.busy);
    let report = run_blocking(&busy, move || backend.call(&args)).await?;
    serde_json::to_string_pretty(&report)
        .map_err(|error| CommandError::from(anyhow::Error::from(error)))
}

pub(crate) async fn pick_archive(app: &tauri::AppHandle) -> Result<Option<String>, CommandError> {
    pick_file(
        app,
        "Choose a local ZIP or 7z archive",
        "Mod archives",
        &["zip", "7z"],
    )
    .await
}

pub(crate) async fn pick_pack(app: &tauri::AppHandle) -> Result<Option<String>, CommandError> {
    pick_file(app, "Choose a pack lockfile", "Pack lockfiles", &["json"]).await
}

async fn pick_file(
    app: &tauri::AppHandle,
    title: &str,
    filter: &str,
    extensions: &[&str],
) -> Result<Option<String>, CommandError> {
    let (sender, receiver) = std::sync::mpsc::channel();
    app.dialog()
        .file()
        .set_title(title)
        .add_filter(filter, extensions)
        .pick_file(move |file| {
            let _ = sender.send(file);
        });
    let picked = tauri::async_runtime::spawn_blocking(move || receiver.recv().ok().flatten())
        .await
        .map_err(|_| CommandError::backend_failed())?;
    Ok(picked
        .and_then(|file| file.into_path().ok())
        .map(|path| path.to_string_lossy().into_owned()))
}

#[cfg(test)]
mod tests {
    use super::{CatalogMod, findings_of, load_collection_image, load_thumbnails, write_clipboard};
    use crate::app::appearance::Appearance;
    use crate::app::auto_images::AutoImages;
    use crate::app::error::CommandError;
    use crate::app::state::AppState;
    use crate::backend::Backend;
    use std::path::PathBuf;

    fn state(backend: Option<Backend>) -> AppState {
        AppState::new(
            backend,
            false,
            Appearance::load(None),
            AutoImages::load(None),
        )
    }

    #[test]
    fn the_health_answer_holds_only_the_findings_and_the_profile() {
        let findings = serde_json::json!([{"code": "LOVELY_MISSING"}]);
        let report = serde_json::json!({
            "scan": {"mods": []}, "findings": findings, "profile": {"name": "default", "issues": []},
        });
        let answer = findings_of(report).expect("findings");
        assert_eq!(
            answer,
            serde_json::json!({"findings": findings, "profile": "default"})
        );
        assert!(findings_of(serde_json::json!({"scan": {}})).is_err());
    }

    fn load(state: &AppState) -> Result<serde_json::Value, CommandError> {
        let mods = vec![CatalogMod {
            bucket: "main".into(),
            mod_id: "lovely".into(),
        }];
        tauri::async_runtime::block_on(load_thumbnails(
            state,
            "balatro".into(),
            mods,
            "batch".into(),
        ))
    }

    #[test]
    fn thumbnails_reach_the_backend_only_while_automatic_images_are_on() {
        let state = state(None);
        assert!(load(&state).is_err());
        state.set_auto_images(false).expect("turn off");
        assert_eq!(load(&state).expect("no download"), serde_json::json!([]));
    }

    #[test]
    fn a_thumbnail_batch_is_not_active_work() {
        let state = state(Some(Backend {
            binary: PathBuf::from("missing-modn-backend"),
            state: PathBuf::new(),
            data: None,
            modules: None,
            evidence: None,
            inactivity_timeout: None,
        }));
        let running = state.thumbnail_runs.start("batch").expect("batch");
        assert!(!state.has_active_work());
        assert_eq!(load(&state).expect_err("in use").code(), "RUN_ID_IN_USE");
        let image = load_collection_image(&state, Vec::new(), "batch".into());
        let refused = tauri::async_runtime::block_on(image).expect_err("in use");
        assert_eq!(refused.code(), "RUN_ID_IN_USE");
        drop(running);
        let _operation = state.runs.start("batch").expect("operation");
        assert_ne!(load(&state).expect_err("no binary").code(), "RUN_ID_IN_USE");
    }

    #[test]
    fn clipboard_write_passes_the_report_text() {
        let mut copied = String::new();
        let result = write_clipboard("{\"scan\":{}}", |text| {
            copied.push_str(text);
            Ok(())
        });
        assert!(result.is_ok());
        assert_eq!(copied, "{\"scan\":{}}");
    }

    #[test]
    fn clipboard_write_maps_a_refusal_to_the_stable_code() {
        let error = write_clipboard("report", |_| Err(())).expect_err("the writer refused");
        assert_eq!(error.code(), "CLIPBOARD_FAILED");
    }

    #[cfg(feature = "verification")]
    mod file_sink {
        use super::super::file_sink;
        use std::ffi::OsString;
        use std::path::PathBuf;
        use std::sync::atomic::{AtomicU64, Ordering};

        static SERIAL: AtomicU64 = AtomicU64::new(0);

        fn unique_folder() -> PathBuf {
            let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
            std::env::temp_dir().join(format!(
                "modn-desktop-file-sink-{}-{serial}",
                std::process::id()
            ))
        }

        #[test]
        fn writes_the_exact_text() {
            let folder = unique_folder();
            std::fs::create_dir(&folder).expect("create the unique folder");
            let path = folder.join("clipboard-report.txt");
            let text = "{\n  \"scan\": {}\n}";
            let result = file_sink(Some(path.clone().into_os_string()), text);
            let written = std::fs::read_to_string(&path).expect("read the report");
            std::fs::remove_dir_all(&folder).expect("remove the unique folder");
            assert_eq!(result, Ok(()));
            assert_eq!(written, text);
        }

        #[test]
        fn rejects_a_missing_or_empty_path() {
            assert_eq!(file_sink(None, "report"), Err(()));
            assert_eq!(file_sink(Some(OsString::new()), "report"), Err(()));
        }

        #[test]
        fn reports_a_missing_parent() {
            let folder = unique_folder();
            let path = folder.join("clipboard-report.txt");
            assert_eq!(file_sink(Some(path.into_os_string()), "report"), Err(()));
            assert!(!folder.exists());
        }
    }
}
