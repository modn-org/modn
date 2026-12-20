use std::fs;
use std::path::Path;

#[cfg(windows)]
mod support;

// The shared module sources use `crate::backend` and `crate::app`, so the
// re-export keeps those paths valid at the test crate root.
#[cfg(windows)]
pub(crate) use support::{app, backend};

fn read(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("cannot read {path:?}: {error}"))
}

fn fn_body<'a>(source: &'a str, marker: &str) -> &'a str {
    let start = source
        .find(marker)
        .unwrap_or_else(|| panic!("missing {marker}"));
    let open = source[start..]
        .find('{')
        .map(|offset| start + offset)
        .unwrap_or_else(|| panic!("{marker} has a body"));
    let mut depth = 0usize;
    for (offset, character) in source[open..].char_indices() {
        match character {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return &source[open..open + offset + 1];
                }
            }
            _ => {}
        }
    }
    panic!("{marker} body ends");
}

#[test]
fn reviewed_install_flows_route_through_one_plan_gate() {
    let operations = read("src/app/commands/operations.rs");
    let archive = fn_body(&operations, "pub(crate) async fn install_archive(");
    assert!(archive.contains("reviewed_install::execute("));
    assert!(archive.contains("Target::Archive"));
    assert!(!archive.contains("run_write("));
    let direct = fn_body(&operations, "pub(crate) async fn install_nxm_direct(");
    assert!(direct.contains("reviewed_install::execute("));
    assert!(direct.contains("Target::NxmDirect"));
    assert!(direct.contains("Target::NxmFomod"));
    assert!(!direct.contains("run_write("));
    let fomod = read("src/app/commands/fomod.rs");
    let local = fn_body(&fomod, "pub(crate) async fn install_fomod(");
    assert!(local.contains("reviewed_install::execute("));
    assert!(local.contains("Target::LocalFomod"));
    assert!(!local.contains("run_write("));
}

#[test]
fn reviewed_install_vets_approvals_and_rechecks_before_the_write() {
    let source = read("src/app/commands/reviewed_install.rs");
    let pipeline = fn_body(&source, "async fn run_pipeline<R: Runner>(");
    let preview = pipeline
        .find("preview_target(")
        .expect("the pipeline must preview the target first");
    let approval = pipeline
        .find("executable_approval(")
        .expect("a blocked plan must offer executable approval");
    let ask = pipeline
        .find("CommandError::approval_required(false, candidates)")
        .expect("the ask must carry the exact executable paths");
    let blocked = pipeline
        .match_indices("CommandError::PlanBlocked")
        .map(|(index, _)| index)
        .find(|index| *index > ask)
        .expect("an unvetted blocker must stay a typed plan block");
    let commit = pipeline
        .find("prepared.commit_args(")
        .expect("the commit must pin the reviewed identity");
    let recheck = pipeline
        .find("fresh_check(")
        .expect("the fresh recheck must run before the write");
    let write = pipeline
        .find("runner.write(commit)")
        .expect("the pipeline must write through the runner");
    let remove = pipeline
        .find("nxm.remove(handle)")
        .expect("a successful NXM install must forget the handle");
    assert!(
        preview < approval,
        "preview must run before approval vetting"
    );
    assert!(approval < ask, "only a vetted plan may ask for approval");
    assert!(ask < blocked, "an unvetted plan must remain blocked");
    assert!(
        commit < recheck,
        "the commit must be built before the recheck"
    );
    assert!(
        recheck < write,
        "the fresh recheck must run before the write"
    );
    assert!(
        write < remove,
        "the handle must be dropped only after the write"
    );
    let recheck_body = fn_body(&source, "async fn fresh_check<R: Runner>(");
    assert!(recheck_body.contains("ensure_review_unchanged("));
    assert!(recheck_body.contains("ensure_plan_unchanged("));
}

#[test]
fn undo_passes_the_approvals_to_the_cli() {
    let source = read("src/app/commands/dispatch.rs");
    let start = source
        .find("CliWrite::Undo")
        .expect("undo is dispatched from cli_write");
    let end = source[start..]
        .find("CliWrite::InstallCollection")
        .map(|offset| start + offset)
        .expect("the next write arm");
    let arm = &source[start..end];
    assert!(
        arm.contains("args::undo(")
            && arm.contains("approvals.allow_native_injector")
            && arm.contains("&approvals.allow_executables"),
        "undo must validate the approvals through args::undo"
    );
}

#[cfg(windows)]
mod game_command_errors {

    use crate::support::{app, backend};
    use std::ffi::OsString;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    struct Fixture {
        state: PathBuf,
        backend: backend::Backend,
        game: backend::Game,
    }

    impl Fixture {
        fn new(binary: &str) -> Self {
            static SEQUENCE: AtomicU64 = AtomicU64::new(1);
            let state = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
                "modn-desktop-game-command-{}-{}",
                std::process::id(),
                SEQUENCE.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(state.join("game")).expect("create disposable game");
            fs::write(state.join("test-backend.marker"), b"disposable").expect("fixture marker");
            let game = backend::Game {
                game_id: "fixture".into(),
                path: state.join("game"),
            };
            let backend = backend::Backend {
                binary: PathBuf::from(binary),
                state: state.clone(),
                data: None,
                modules: None,
                evidence: None,
                inactivity_timeout: None,
            };
            Self {
                state,
                backend,
                game,
            }
        }

        fn registration_args(&self, scenario: &str) -> Vec<OsString> {
            vec![
                "game".into(),
                "add".into(),
                self.game.game_id.clone().into(),
                "--path".into(),
                self.game.path.clone().into_os_string(),
                "--fixture-scenario".into(),
                scenario.into(),
            ]
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.state).expect("remove only this fixture");
        }
    }

    fn fixture_binary() -> Option<&'static str> {
        // The `verification` feature builds the fixture binary. Without it,
        // Cargo can still name a stale binary from an earlier build, so the
        // feature itself decides whether a fixture exists.
        if !cfg!(feature = "verification") {
            return None;
        }
        option_env!("CARGO_BIN_EXE_modn-desktop-test-backend")
    }

    #[test]
    fn a_game_refusal_keeps_the_cli_code_in_the_command_error() {
        let Some(binary) = fixture_binary() else {
            return;
        };
        let fixture = Fixture::new(binary);
        let busy = Arc::new(app::state::Busy::default());
        let backend = fixture.backend.clone();
        let args = fixture.registration_args("refuse");
        let error = tauri::async_runtime::block_on(app::blocking::run_blocking(&busy, move || {
            backend.call_with_inactivity_timeout(&args)
        }))
        .expect_err("the fixture refuses the registration");
        assert_eq!(error.code(), "PLAN_BLOCKED");
        let serialized = serde_json::to_string(&error).expect("serializable error");
        assert!(!serialized.contains("fixture secret"));
    }

    #[test]
    fn a_game_inactivity_timeout_reaches_backend_timeout() {
        let Some(binary) = fixture_binary() else {
            return;
        };
        let fixture = Fixture::new(binary);
        let busy = Arc::new(app::state::Busy::default());
        let backend = fixture
            .backend
            .clone()
            .with_inactivity_timeout(Duration::from_millis(250));
        let args = fixture.registration_args("silent");
        let error = tauri::async_runtime::block_on(app::blocking::run_blocking(&busy, move || {
            backend.call_with_inactivity_timeout(&args)
        }))
        .expect_err("a silent registration must stop");
        assert_eq!(error.code(), "BACKEND_TIMEOUT");
    }
}

#[test]
fn the_webview_undo_wrapper_sends_approvals_and_documents_the_error() {
    let source = read("ui/js/api/library.js");
    let start = source
        .find("export async function undo(")
        .expect("undo wrapper");
    let end = source[start..]
        .find("\n}")
        .map(|offset| start + offset)
        .expect("undo wrapper ends");
    let wrapper = &source[start..end];
    assert!(wrapper.contains("allowNativeInjector"));
    assert!(wrapper.contains("allowExecutables"));
    assert!(
        read("ui/js/api.js").contains("@property {ApprovalRequest} [approval]"),
        "the error's approval field must be documented"
    );
}

#[test]
fn guard_close_checks_has_active_work_across_runs_and_busy() {
    let source = read("src/app.rs");
    let start = source
        .find("fn guard_close(")
        .expect("guard_close exists in src/app.rs");
    let body = &source[start..];
    assert!(
        body.contains("has_active_work()"),
        "guard_close must check AppState::has_active_work()"
    );
    assert!(
        !body.contains("busy.is_busy()"),
        "guard_close must not check busy.is_busy() alone"
    );
}
