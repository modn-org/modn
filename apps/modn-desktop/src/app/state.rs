use crate::backend::{Backend, CancelToken, LaunchProfile};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use super::appearance::{Appearance, AppearanceMode};
use super::auto_images::AutoImages;
use super::error::CommandError;
use super::media::MediaFiles;
use super::nxm_links::NxmLinks;
use super::update_settings::{UpdatePreferences, UpdateSettings};
use super::work_gate::WorkGate;

pub(crate) struct AppState {
    backend: Option<Backend>,
    launch_profile: LaunchProfile,
    default_theme: bool,
    appearance: Mutex<Appearance>,
    auto_images: Mutex<AutoImages>,
    update_settings: Mutex<UpdateSettings>,
    themes: Mutex<ThemeAssets>,
    theme_ticket: AtomicU64,
    pub(crate) gate: Arc<WorkGate>,
    pub(crate) busy: Arc<Busy>,
    pub(crate) runs: Arc<Runs>,
    pub(crate) thumbnail_runs: Arc<Runs>,
    pub(crate) media: MediaFiles,
    pub(crate) nxm: NxmLinks,
}

impl AppState {
    pub(crate) fn new(
        backend: Option<Backend>,
        default_theme: bool,
        appearance: Appearance,
        auto_images: AutoImages,
    ) -> Self {
        Self {
            backend,
            launch_profile: LaunchProfile::Standard,
            default_theme,
            appearance: Mutex::new(appearance),
            auto_images: Mutex::new(auto_images),
            update_settings: Mutex::new(UpdateSettings::load(None)),
            themes: Mutex::new(ThemeAssets::default()),
            theme_ticket: AtomicU64::new(0),
            gate: Arc::default(),
            busy: Arc::new(Busy::default()),
            runs: Arc::new(Runs::default()),
            thumbnail_runs: Arc::new(Runs::default()),
            media: MediaFiles::default(),
            nxm: NxmLinks::default(),
        }
    }

    pub(crate) fn backend(&self) -> Result<Backend, CommandError> {
        self.backend
            .clone()
            .ok_or_else(CommandError::backend_failed)
    }

    pub(crate) fn has_active_work(&self) -> bool {
        self.runs.has_active() || self.busy.is_busy()
    }

    pub(crate) fn with_launch_profile(mut self, launch_profile: LaunchProfile) -> Self {
        self.launch_profile = launch_profile;
        self
    }

    pub(crate) fn launch_profile(&self) -> LaunchProfile {
        self.launch_profile
    }

    pub(crate) fn default_theme(&self) -> bool {
        self.default_theme
    }

    pub(crate) fn appearance(&self) -> AppearanceMode {
        self.appearance
            .lock()
            .map(|appearance| appearance.mode())
            .unwrap_or_default()
    }

    pub(crate) fn set_appearance(&self, mode: AppearanceMode) -> Result<(), CommandError> {
        let mut appearance = self
            .appearance
            .lock()
            .map_err(|_| CommandError::new("IO_ERROR"))?;
        appearance
            .set(mode)
            .map_err(|_| CommandError::new("IO_ERROR"))
    }

    pub(crate) fn auto_images(&self) -> bool {
        self.auto_images.lock().is_ok_and(|images| images.enabled())
    }

    pub(crate) fn set_auto_images(&self, enabled: bool) -> Result<(), CommandError> {
        self.auto_images
            .lock()
            .map_err(|_| CommandError::new("IO_ERROR"))?
            .set(enabled)
            .map_err(|_| CommandError::new("IO_ERROR"))
    }

    pub(crate) fn with_update_settings(mut self, settings: UpdateSettings) -> Self {
        self.update_settings = Mutex::new(settings);
        self
    }

    pub(crate) fn update_settings(&self) -> UpdatePreferences {
        self.update_settings
            .lock()
            .map(|settings| settings.preferences())
            .unwrap_or_default()
    }

    pub(crate) fn set_update_settings(
        &self,
        preferences: UpdatePreferences,
    ) -> Result<(), CommandError> {
        self.update_settings
            .lock()
            .map_err(|_| CommandError::new("IO_ERROR"))?
            .set(preferences)
            .map_err(|_| CommandError::new("IO_ERROR"))
    }

    pub(crate) fn next_theme_ticket(&self) -> u64 {
        let Ok(mut assets) = self.themes.lock() else {
            return self.theme_ticket.fetch_add(1, Ordering::SeqCst) + 1;
        };
        let ticket = self.theme_ticket.fetch_add(1, Ordering::SeqCst) + 1;
        assets.latest_ticket = ticket;
        ticket
    }

    pub(crate) fn store_theme_root_if_latest(&self, ticket: u64, root: Option<PathBuf>) -> bool {
        let Ok(mut assets) = self.themes.lock() else {
            return false;
        };
        if assets.latest_ticket != ticket {
            return false;
        }
        assets.remember(ticket, root);
        true
    }

    pub(crate) fn theme_root(&self, ticket: u64) -> Option<PathBuf> {
        self.themes
            .lock()
            .ok()
            .and_then(|assets| assets.root(ticket))
    }
}

const RECENT_THEME_ROOTS: usize = 8;

#[derive(Default)]
pub(crate) struct ThemeAssets {
    latest_ticket: u64,
    recent: VecDeque<(u64, Option<PathBuf>)>,
}

impl ThemeAssets {
    fn remember(&mut self, ticket: u64, root: Option<PathBuf>) {
        self.recent.retain(|(recent, _)| *recent != ticket);
        self.recent.push_back((ticket, root));
        while self.recent.len() > RECENT_THEME_ROOTS {
            self.recent.pop_front();
        }
    }

    fn root(&self, ticket: u64) -> Option<PathBuf> {
        self.recent
            .iter()
            .find(|(recent, _)| *recent == ticket)
            .and_then(|(_, root)| root.clone())
    }
}

#[derive(Default)]
pub(crate) struct Busy {
    count: AtomicUsize,
}

impl Busy {
    pub(crate) fn begin(self: &Arc<Self>) -> BusyGuard {
        self.count.fetch_add(1, Ordering::SeqCst);
        BusyGuard {
            busy: Arc::clone(self),
        }
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.count.load(Ordering::SeqCst) > 0
    }
}

pub(crate) struct BusyGuard {
    busy: Arc<Busy>,
}

impl Drop for BusyGuard {
    fn drop(&mut self) {
        self.busy.count.fetch_sub(1, Ordering::SeqCst);
    }
}

#[derive(Default)]
pub(crate) struct Runs {
    tokens: Mutex<HashMap<String, CancelToken>>,
}

impl Runs {
    pub(crate) fn start(self: &Arc<Self>, run_id: &str) -> Result<RunGuard, CommandError> {
        let token = CancelToken::new();
        let mut tokens = self
            .tokens
            .lock()
            .map_err(|_| CommandError::backend_failed())?;
        if tokens.contains_key(run_id) {
            return Err(CommandError::run_in_use());
        }
        tokens.insert(run_id.to_string(), token.clone());
        drop(tokens);
        Ok(RunGuard {
            runs: Arc::clone(self),
            run_id: run_id.to_string(),
            token,
        })
    }

    pub(crate) fn cancel(&self, run_id: &str) -> bool {
        let Ok(tokens) = self.tokens.lock() else {
            return false;
        };
        match tokens.get(run_id) {
            Some(token) => {
                token.cancel();
                true
            }
            None => false,
        }
    }

    pub(crate) fn has_active(&self) -> bool {
        let Ok(tokens) = self.tokens.lock() else {
            return true;
        };
        !tokens.is_empty()
    }
}

pub(crate) struct RunGuard {
    runs: Arc<Runs>,
    run_id: String,
    token: CancelToken,
}

impl RunGuard {
    pub(crate) fn token(&self) -> CancelToken {
        self.token.clone()
    }

    pub(crate) fn run_id(&self) -> &str {
        &self.run_id
    }
}

impl Drop for RunGuard {
    fn drop(&mut self) {
        if let Ok(mut tokens) = self.runs.tokens.lock() {
            tokens.remove(&self.run_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AppState, Appearance, AppearanceMode, AutoImages, Busy, LaunchProfile, RECENT_THEME_ROOTS,
        Runs,
    };
    use std::sync::Arc;

    fn new_state() -> AppState {
        AppState::new(None, false, Appearance::load(None), AutoImages::load(None))
    }

    #[test]
    fn a_running_thumbnail_batch_does_not_hold_the_window_open() {
        let state = new_state();
        let _batch = state.thumbnail_runs.start("batch-1").expect("start");
        assert!(!state.has_active_work());
        let _write = state.runs.start("run-1").expect("start");
        assert!(state.has_active_work());
    }

    #[test]
    fn busy_guard_tracks_running_calls() {
        let busy = Arc::new(Busy::default());
        assert!(!busy.is_busy());
        let guard = busy.begin();
        assert!(busy.is_busy());
        drop(guard);
        assert!(!busy.is_busy());
    }

    #[test]
    fn cancel_reaches_the_token_of_a_running_run() {
        let runs = Arc::new(Runs::default());
        let run = runs.start("run-1").expect("first start");
        assert!(!run.token().is_cancelled());
        assert!(runs.cancel("run-1"));
        assert!(run.token().is_cancelled());
    }

    #[test]
    fn cancelling_an_unknown_run_is_a_no_op() {
        let runs = Arc::new(Runs::default());
        let run = runs.start("run-1").expect("first start");
        assert!(!runs.cancel("run-2"));
        assert!(!run.token().is_cancelled());
    }

    #[test]
    fn finished_runs_are_removed_from_the_registry() {
        let runs = Arc::new(Runs::default());
        let run = runs.start("run-1").expect("first start");
        drop(run);
        assert!(!runs.cancel("run-1"));
    }

    #[test]
    fn a_second_run_with_the_same_id_is_refused_and_the_first_stays_cancellable() {
        let runs = Arc::new(Runs::default());
        let first = runs.start("run-1").expect("first start");
        let error = runs.start("run-1").err().expect("the id is occupied");
        assert_eq!(error.code(), "RUN_ID_IN_USE");
        assert!(runs.cancel("run-1"));
        assert!(first.token().is_cancelled());
    }

    #[test]
    fn the_first_guard_removes_only_its_own_entry() {
        let runs = Arc::new(Runs::default());
        let first = runs.start("run-1").expect("first start");
        drop(first);

        let second = runs.start("run-1").expect("the id is free again");
        assert!(runs.cancel("run-1"));
        assert!(second.token().is_cancelled());
        drop(second);
        assert!(!runs.cancel("run-1"));
    }

    #[test]
    fn each_ticket_serves_its_own_root_and_keeps_serving_after_the_next_one() {
        let state = new_state();
        assert!(state.theme_root(1).is_none());
        let first = std::env::temp_dir().join("modn-desktop-themed-first");
        let second = std::env::temp_dir().join("modn-desktop-themed-second");
        let first_ticket = state.next_theme_ticket();
        assert!(state.store_theme_root_if_latest(first_ticket, Some(first.clone())));
        assert_eq!(state.theme_root(first_ticket), Some(first.clone()));
        let second_ticket = state.next_theme_ticket();
        assert!(state.store_theme_root_if_latest(second_ticket, Some(second.clone())));
        assert_eq!(state.theme_root(second_ticket), Some(second));
        assert_eq!(
            state.theme_root(first_ticket),
            Some(first),
            "the outgoing ticket keeps its root while the webview swaps stylesheets"
        );
        let cleared = state.next_theme_ticket();
        assert!(state.store_theme_root_if_latest(cleared, None));
        assert!(state.theme_root(cleared).is_none());
    }

    #[test]
    fn only_the_most_recent_tickets_keep_a_root() {
        let state = new_state();
        let mut tickets = Vec::new();
        for index in 0..=RECENT_THEME_ROOTS {
            let ticket = state.next_theme_ticket();
            let root = std::env::temp_dir().join(format!("modn-desktop-themed-{index}"));
            assert!(state.store_theme_root_if_latest(ticket, Some(root.clone())));
            assert_eq!(state.theme_root(ticket), Some(root));
            tickets.push(ticket);
        }
        assert!(
            state.theme_root(tickets[0]).is_none(),
            "a ticket outside the bounded map must not serve a file"
        );
    }

    #[test]
    fn an_older_ticket_finishing_last_leaves_the_newer_root() {
        let state = new_state();
        let older = state.next_theme_ticket();
        let newer = state.next_theme_ticket();
        let older_root = std::env::temp_dir().join("modn-desktop-themed-older");
        let newer_root = std::env::temp_dir().join("modn-desktop-themed-newer");
        assert!(state.store_theme_root_if_latest(newer, Some(newer_root.clone())));
        assert!(!state.store_theme_root_if_latest(older, Some(older_root)));
        assert_eq!(state.theme_root(newer), Some(newer_root));
        assert!(
            state.theme_root(older).is_none(),
            "a superseded resolve must not pin its asset root"
        );
    }

    #[test]
    fn a_superseded_failure_does_not_clear_the_newer_root() {
        let state = new_state();
        let older = state.next_theme_ticket();
        let newer = state.next_theme_ticket();
        let newer_root = std::env::temp_dir().join("modn-desktop-themed-newer");
        assert!(state.store_theme_root_if_latest(newer, Some(newer_root.clone())));
        assert!(!state.store_theme_root_if_latest(older, None));
        assert_eq!(state.theme_root(newer), Some(newer_root));
    }

    #[test]
    fn the_default_theme_flag_is_read_from_the_state() {
        assert!(
            AppState::new(None, true, Appearance::load(None), AutoImages::load(None))
                .default_theme()
        );
        assert!(!new_state().default_theme());
    }

    #[test]
    fn the_launch_profile_defaults_to_standard_and_can_be_set_to_dev() {
        assert_eq!(new_state().launch_profile(), LaunchProfile::Standard);
        assert_eq!(
            new_state()
                .with_launch_profile(LaunchProfile::Dev)
                .launch_profile(),
            LaunchProfile::Dev
        );
    }

    #[test]
    fn the_appearance_mode_starts_from_the_saved_value_and_changes() {
        let state = new_state();
        assert_eq!(state.appearance(), AppearanceMode::Dark);
        state
            .set_appearance(AppearanceMode::Light)
            .expect("save the appearance");
        assert_eq!(state.appearance(), AppearanceMode::Light);
    }

    #[test]
    fn active_work_covers_all_run_and_busy_guard_combinations() {
        let state = new_state();
        assert!(!state.runs.has_active());
        assert!(!state.busy.is_busy());
        assert!(!state.has_active_work());

        let run_one = state.runs.start("run-1").expect("first run");
        assert!(state.runs.has_active());
        assert!(!state.busy.is_busy());
        assert!(state.has_active_work());

        let busy_guard = state.busy.begin();
        assert!(state.runs.has_active());
        assert!(state.busy.is_busy());
        assert!(state.has_active_work());

        drop(busy_guard);
        assert!(state.runs.has_active());
        assert!(!state.busy.is_busy());
        assert!(
            state.has_active_work(),
            "active work must remain true between blocking calls while a run is held"
        );

        let run_two = state.runs.start("run-2").expect("second concurrent run");
        drop(run_one);
        assert!(state.runs.has_active());
        assert!(state.has_active_work());
        drop(run_two);
        assert!(!state.runs.has_active());
        assert!(!state.has_active_work());

        let busy_only = state.busy.begin();
        assert!(!state.runs.has_active());
        assert!(state.busy.is_busy());
        assert!(state.has_active_work());

        drop(busy_only);
        assert!(!state.has_active_work());
    }
}
