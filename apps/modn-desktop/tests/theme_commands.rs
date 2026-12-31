#[cfg(any(windows, target_os = "linux"))]
#[path = "../src/app/commands/args.rs"]
mod args;

#[cfg(any(windows, target_os = "linux"))]
#[path = "../src/app/theme_assets.rs"]
mod theme_assets;

#[cfg(any(windows, target_os = "linux"))]
mod support;

#[cfg(any(windows, target_os = "linux"))]
pub(crate) use support::{app, backend};

#[cfg(any(windows, target_os = "linux"))]
mod theme_commands {

    use crate::args;
    use crate::support::{app, backend};
    use serde_json::Value;
    use std::ffi::OsString;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct Fixture {
        state: PathBuf,
        backend: backend::Backend,
    }

    fn new_state() -> app::state::AppState {
        app::state::AppState::new(
            None,
            false,
            app::appearance::Appearance::load(None),
            app::auto_images::AutoImages::load(None),
        )
    }

    impl Fixture {
        fn new(binary: &str) -> Self {
            static SEQUENCE: AtomicU64 = AtomicU64::new(1);
            let state = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
                "modn-desktop-theme-{}-{}",
                std::process::id(),
                SEQUENCE.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&state).expect("create the disposable state");
            fs::write(state.join("test-backend.marker"), b"disposable").expect("fixture marker");
            let backend = backend::Backend {
                binary: PathBuf::from(binary),
                state: state.clone(),
                data: None,
                modules: None,
                evidence: None,
                inactivity_timeout: None,
            };
            Self { state, backend }
        }

        fn call(&self, tail: &[&str]) -> Value {
            let busy = Arc::new(app::state::Busy::default());
            let backend = self.backend.clone();
            let args: Vec<OsString> = tail.iter().map(|arg| OsString::from(*arg)).collect();
            tauri::async_runtime::block_on(app::blocking::run_blocking(&busy, move || {
                backend.call(&args)
            }))
            .expect("the fixture answers")
        }

        fn recorded(&self) -> Vec<String> {
            serde_json::from_str(
                &fs::read_to_string(self.state.join("last-args.json"))
                    .expect("the fixture records its arguments"),
            )
            .expect("valid argument record")
        }

        fn expected(&self, tail: &[&str]) -> Vec<String> {
            let mut expected = vec![
                "--json".to_string(),
                "--state-dir".to_string(),
                self.state.to_string_lossy().into_owned(),
            ];
            expected.extend(tail.iter().map(|arg| (*arg).to_string()));
            expected
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.state).expect("remove only this fixture");
        }
    }

    fn fixture_binary() -> Option<&'static str> {
        if !cfg!(feature = "verification") {
            return None;
        }
        option_env!("CARGO_BIN_EXE_modn-desktop-test-backend")
    }

    #[test]
    fn theme_list_sends_the_game_selection() {
        let Some(binary) = fixture_binary() else {
            return;
        };
        let fixture = Fixture::new(binary);
        let tail = ["theme", "list", "--game", "fixture"];
        let answer = fixture.call(&tail);
        assert_eq!(fixture.recorded(), fixture.expected(&tail));
        assert_eq!(answer["themes"][0]["id"], "night-city");
        assert_eq!(answer["diagnostics"], serde_json::json!([]));
    }

    #[test]
    fn theme_resolve_names_an_existing_asset_directory() {
        let Some(binary) = fixture_binary() else {
            return;
        };
        let fixture = Fixture::new(binary);
        let tail = ["theme", "resolve", "--game", "fixture"];
        let answer = fixture.call(&tail);
        assert_eq!(fixture.recorded(), fixture.expected(&tail));
        let root = answer["theme"]["assets_dir"]
            .as_str()
            .expect("the fixture names its theme directory");
        assert!(PathBuf::from(root).is_absolute());
        assert!(PathBuf::from(root).is_dir());
        assert_eq!(answer["theme"]["css"], ".modn-app{}");
        assert_eq!(answer["fallback"], Value::Null);
    }

    #[test]
    fn theme_select_sends_the_pair_and_optional_variant() {
        let Some(binary) = fixture_binary() else {
            return;
        };
        let fixture = Fixture::new(binary);
        let tail = [
            "theme",
            "select",
            "fixture",
            "night-city",
            "--variant",
            "neon",
        ];
        let answer = fixture.call(&tail);
        assert_eq!(fixture.recorded(), fixture.expected(&tail));
        assert_eq!(answer["selected"]["game"], "fixture");
        assert_eq!(answer["selected"]["theme"], "night-city");
    }

    #[test]
    fn theme_select_none_sends_the_explicit_default() {
        let Some(binary) = fixture_binary() else {
            return;
        };
        let fixture = Fixture::new(binary);
        let tail = ["theme", "select", "fixture", "--none"];
        let built: Vec<String> = args::theme_select_none("fixture")
            .expect("a valid game id")
            .into_iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(built, tail);
        fixture.call(&tail);
        assert_eq!(fixture.recorded(), fixture.expected(&tail));
    }

    #[test]
    fn theme_reset_reports_the_cleared_games() {
        let Some(binary) = fixture_binary() else {
            return;
        };
        let fixture = Fixture::new(binary);
        let tail = ["theme", "reset", "--game", "fixture"];
        let answer = fixture.call(&tail);
        assert_eq!(fixture.recorded(), fixture.expected(&tail));
        assert_eq!(answer["reset"][0], "fixture");
    }

    #[test]
    fn theme_register_sends_the_chosen_folder() {
        let Some(binary) = fixture_binary() else {
            return;
        };
        let fixture = Fixture::new(binary);
        let folder = fixture.state.join("import");
        fs::create_dir(&folder).expect("create the import folder");
        let folder = folder.to_string_lossy().into_owned();
        let tail = ["theme", "register", folder.as_str()];
        let answer = fixture.call(&tail);
        assert_eq!(fixture.recorded(), fixture.expected(&tail));
        assert_eq!(answer["registered"]["id"], "night-city");
        assert_eq!(answer["digest"], "blake3:fixture");
    }

    #[test]
    fn a_resolved_theme_folder_is_served_through_its_ticket() {
        let Some(binary) = fixture_binary() else {
            return;
        };
        let fixture = Fixture::new(binary);
        let answer = fixture.call(&["theme", "resolve", "--game", "fixture"]);
        let root = PathBuf::from(
            answer["theme"]["assets_dir"]
                .as_str()
                .expect("the fixture names its theme directory"),
        );
        fs::write(root.join("assets/icon.png"), b"\x89PNG fixture").expect("write the asset");
        let state = new_state();
        let ticket = state.next_theme_ticket();
        assert!(state.store_theme_root_if_latest(ticket, Some(root.clone())));
        let base = crate::theme_assets::ticket_base(ticket);
        assert!(base.ends_with(&format!("localhost/t/{ticket}/")), "{base}");
        let response = crate::theme_assets::load_ticket_asset(
            "GET",
            &format!("/t/{ticket}/assets/icon.png"),
            |ticket| state.theme_root(ticket),
        );
        assert_eq!(response.status, 200);
        assert_eq!(response.content_type, Some("image/png"));
        assert_eq!(response.body, b"\x89PNG fixture".to_vec());
        let unserved = crate::theme_assets::load_ticket_asset("GET", "/assets/icon.png", |_| None);
        assert_eq!(unserved.status, 404);
        assert!(unserved.body.is_empty());
    }

    #[test]
    fn clearing_the_theme_keeps_an_in_flight_resolve_from_pinning_its_root() {
        let state = new_state();
        let in_flight = state.next_theme_ticket();
        let root = std::env::temp_dir().join("modn-desktop-theme-cleared");
        let cleared = state.next_theme_ticket();
        assert!(state.store_theme_root_if_latest(cleared, None));
        assert!(
            !state.store_theme_root_if_latest(in_flight, Some(root)),
            "a resolve that finishes after clearTheme must not pin its root"
        );
        assert_eq!(state.theme_root(in_flight), None);
        assert_eq!(state.theme_root(cleared), None);
    }

    #[test]
    fn a_theme_switch_keeps_the_outgoing_ticket_served() {
        let Some(binary) = fixture_binary() else {
            return;
        };
        let fixture = Fixture::new(binary);
        let answer = fixture.call(&["theme", "resolve", "--game", "fixture"]);
        let root = PathBuf::from(
            answer["theme"]["assets_dir"]
                .as_str()
                .expect("the fixture names its theme directory"),
        );
        fs::write(root.join("assets/night.webp"), b"outgoing").expect("write the asset");
        let state = new_state();
        let outgoing = state.next_theme_ticket();
        assert!(state.store_theme_root_if_latest(outgoing, Some(root.clone())));
        let incoming = state.next_theme_ticket();
        assert!(state.store_theme_root_if_latest(incoming, None));
        assert_eq!(state.theme_root(incoming), None);
        assert_eq!(
            state.theme_root(outgoing),
            Some(root),
            "the outgoing stylesheet keeps resolving its assets while JS swaps"
        );
        let response = crate::theme_assets::load_ticket_asset(
            "GET",
            &format!("/t/{outgoing}/assets/night.webp"),
            |ticket| state.theme_root(ticket),
        );
        assert_eq!(response.status, 200);
        assert_eq!(response.body, b"outgoing".to_vec());
    }
}
