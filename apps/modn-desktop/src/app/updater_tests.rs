use super::{
    UpdateChannel, close_for_install, is_installed_build_at, normalize_pubkey, preflight,
    restart_keeps_arguments, unavailable,
};
use crate::app::error::CommandError;
use crate::app::state::Runs;
use crate::app::work_gate::{ClosedGate, WorkGate};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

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

fn close(
    gate: &Arc<WorkGate>,
    runs: &Arc<Runs>,
    executable: &Path,
) -> Result<ClosedGate, CommandError> {
    let run = runs.start("update").expect("run");
    tauri::async_runtime::block_on(close_for_install(
        gate,
        &run,
        executable,
        Duration::from_millis(300),
    ))
}

#[test]
fn an_update_waits_for_work_and_then_refuses() {
    let directory = temp_directory("busy");
    let executable = directory.join("modn-desktop.exe");
    let gate = Arc::new(WorkGate::default());
    let runs = Arc::new(Runs::default());
    let _update = gate.enter().expect("update");

    let work = gate.enter().expect("work");
    let error = close(&gate, &runs, &executable).err().expect("refused");
    assert_eq!(error.code(), "UPDATE_BUSY");
    assert!(gate.enter().is_ok(), "the refused update opens no gap");

    let finisher = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        drop(work);
    });
    let closed = close(&gate, &runs, &executable).expect("closed");
    finisher.join().expect("finisher");
    assert_eq!(gate.enter().err().expect("refused").code(), "APP_UPDATING");
    drop(closed);
    let _ = fs::remove_dir_all(&directory);
}

#[test]
fn a_cancelled_update_does_not_reach_the_installer() {
    let directory = temp_directory("cancelled");
    let gate = Arc::new(WorkGate::default());
    let runs = Arc::new(Runs::default());
    let run = runs.start("update").expect("run");
    assert!(runs.cancel("update"));
    let install = || {
        tauri::async_runtime::block_on(close_for_install(
            &gate,
            &run,
            &directory.join("modn-desktop.exe"),
            Duration::from_secs(5),
        ))
        .err()
        .expect("cancelled")
    };
    assert_eq!(install().code(), "CANCELLED");
    let work = [gate.enter().expect("update"), gate.enter().expect("work")];
    assert_eq!(install().code(), "CANCELLED", "a cancel ends the wait");
    drop(work);
    assert!(gate.enter().is_ok());
    let _ = fs::remove_dir_all(&directory);
}

#[cfg(windows)]
#[test]
fn a_running_program_beside_the_app_blocks_the_installer() {
    use std::os::windows::fs::OpenOptionsExt;

    let directory = temp_directory("sibling");
    let executable = directory.join("modn-desktop.exe");
    fs::write(&executable, b"app").expect("app");
    let sibling = directory.join("modn.exe");
    fs::write(&sibling, b"cli").expect("cli");
    let gate = Arc::new(WorkGate::default());
    let runs = Arc::new(Runs::default());

    let in_use = fs::File::options()
        .read(true)
        .share_mode(1)
        .open(&sibling)
        .expect("hold the program");
    let error = close(&gate, &runs, &executable).err().expect("refused");
    assert_eq!(error.code(), "UPDATE_PROGRAM_RUNNING");
    drop(in_use);

    let _itself = fs::File::options()
        .read(true)
        .share_mode(1)
        .open(&executable)
        .expect("hold the app");
    for spelling in ["modn-desktop.exe", "MODN-DESKTOP.EXE"] {
        assert!(close(&gate, &runs, &directory.join(spelling)).is_ok());
    }
    let _ = fs::remove_dir_all(&directory);
}

#[test]
fn a_restart_does_not_open_the_same_nexus_link_again() {
    let keeps = |arg: &str| restart_keeps_arguments([arg.into()].into_iter());
    assert!(keeps("--dev"));
    assert!(!keeps("nxm://cyberpunk2077/mods/1/files/2"));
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
