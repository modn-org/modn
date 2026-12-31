#[path = "backend/config.rs"]
mod config;
#[path = "backend/error.rs"]
pub(crate) mod error;
#[path = "backend/plan.rs"]
mod plan;
#[path = "backend/progress.rs"]
mod progress;

#[cfg(test)]
pub(crate) use config::{DEFAULT_THEME_FLAG, SILENT_FLAG};
pub(crate) use config::{NXM_HANDLER_FLAGS, has_default_theme_flag, has_silent_flag};
pub(crate) use error::{BackendError, BackendErrorKind};
pub(crate) use modn_cli_protocol::ProgressEvent;
use modn_cli_protocol::diagnostics_log::{self, LogEntry};
pub(crate) use plan::PlanDocument;
pub(crate) use progress::CancelToken;

use anyhow::{Context, Result, bail};
use blake3::Hasher;
use progress::{
    CommitPolicy, DEFAULT_INACTIVITY_TIMEOUT, Deadline, EOF_GRACE, ExecPolicy, FIXED_DEADLINE,
    ProgressSink,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use std::time::Duration;

pub(crate) const ANSWER_LIMIT: u64 = 16 * 1024 * 1024;
pub(crate) const STDERR_LIMIT: usize = 1024 * 1024;
const ARCHIVE_LIMIT: u64 = 4 * 1024 * 1024 * 1024;
static SEQUENCE: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug)]
pub(crate) struct Backend {
    pub binary: PathBuf,
    pub state: PathBuf,
    pub data: Option<PathBuf>,
    pub modules: Option<PathBuf>,
    pub evidence: Option<PathBuf>,
    pub inactivity_timeout: Option<Duration>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub(crate) struct Game {
    pub game_id: String,
    pub path: PathBuf,
}

#[derive(Clone, Debug)]
pub(crate) struct Review {
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "Only the backend contract test's install helper reads this; the desktop commits through call_with_progress"
        )
    )]
    pub game: Game,
    pub archive: PathBuf,
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "Only the backend contract test's install helper reads this; the desktop commits through call_with_progress"
        )
    )]
    pub digest: Vec<u8>,
    pub plan: PlanDocument,
}

impl Backend {
    pub(super) fn empty() -> Self {
        Self {
            binary: PathBuf::new(),
            state: PathBuf::new(),
            data: None,
            modules: None,
            evidence: None,
            inactivity_timeout: None,
        }
    }

    pub fn from_args() -> Result<Self> {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(Path::to_path_buf));
        let local_app_data = std::env::var_os("LOCALAPPDATA")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from);
        let defaults = config::LaunchDefaults {
            exe_dir: exe_dir.as_deref(),
            local_app_data: local_app_data.as_deref(),
        };
        config::parse_args_with(std::env::args_os().skip(1), defaults)
    }

    #[cfg(test)]
    fn parse_args<I>(args: I) -> Result<Self>
    where
        I: IntoIterator<Item = OsString>,
    {
        config::parse_args_with(args, config::LaunchDefaults::empty())
    }

    #[must_use]
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "Only the backend contract test sets a timeout; the desktop uses the default"
        )
    )]
    pub fn with_inactivity_timeout(mut self, timeout: Duration) -> Self {
        self.inactivity_timeout = Some(timeout);
        self
    }

    fn exec(&self, args: &[OsString], policy: ExecPolicy<'_>) -> Result<Value, BackendError> {
        progress::exec(self, args, policy).inspect_err(|error| self.log_error(args, error))
    }

    pub fn call_with_progress(
        &self,
        args: &[OsString],
        cancel: &CancelToken,
        on_event: &mut dyn FnMut(ProgressEvent),
    ) -> Result<Value, BackendError> {
        let timeout = self
            .inactivity_timeout
            .unwrap_or(DEFAULT_INACTIVITY_TIMEOUT);
        self.exec(
            args,
            ExecPolicy {
                deadline: Deadline::Inactivity(timeout),
                commit: CommitPolicy::ProgressCommitEvent,
                eof_grace: EOF_GRACE,
                progress: Some(ProgressSink { cancel, on_event }),
            },
        )
    }

    pub fn call_with_inactivity_timeout(&self, args: &[OsString]) -> Result<Value, BackendError> {
        let timeout = self
            .inactivity_timeout
            .unwrap_or(DEFAULT_INACTIVITY_TIMEOUT);
        self.exec(
            args,
            ExecPolicy {
                deadline: Deadline::Inactivity(timeout),
                commit: CommitPolicy::StdoutStarted,
                eof_grace: EOF_GRACE,
                progress: None,
            },
        )
    }

    pub fn call(&self, args: &[OsString]) -> Result<Value, BackendError> {
        self.exec(
            args,
            ExecPolicy {
                deadline: Deadline::Fixed(FIXED_DEADLINE),
                commit: CommitPolicy::None,
                eof_grace: EOF_GRACE,
                progress: None,
            },
        )
    }

    fn log_error(&self, args: &[OsString], error: &BackendError) {
        let code = match (error.kind(), error.code()) {
            (BackendErrorKind::Cancelled, _) | (BackendErrorKind::Refused, Some(_)) => return,
            (BackendErrorKind::Timeout, _) => "BACKEND_TIMEOUT",
            (_, Some(code)) => code,
            (_, None) => "BACKEND_FAILED",
        };
        let op = operation(args);
        let details = safe_log_details(&op, error);
        let entry = LogEntry::now("desktop", code, &op, &details);
        let _ = diagnostics_log::append(&self.state, &entry);
    }

    pub fn games(&self) -> Result<Vec<Game>> {
        Ok(serde_json::from_value(
            self.call(&["game".into(), "list".into()])?,
        )?)
    }

    fn selected(&self, game: &Game) -> Result<Vec<OsString>> {
        if !self.games()?.contains(game) {
            bail!("Game registration changed. Refresh and select the installation again");
        }
        Ok(vec!["--game".into(), game.game_id.clone().into()])
    }

    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "Only the backend contract test lists owned packages through this helper; the desktop reads library state through call"
        )
    )]
    pub fn read(&self, game: &Game, action: &str) -> Result<Value> {
        if !["list", "doctor"].contains(&action) {
            bail!("Unsupported read action");
        }
        let mut args = self.selected(game)?;
        args.extend([
            action.into(),
            "--path".into(),
            game.path.clone().into_os_string(),
        ]);
        Ok(self.call(&args)?)
    }

    fn preview(&self, game: &Game, archive: &Path) -> Result<PlanDocument> {
        let mut args = self.selected(game)?;
        args.extend([
            "install".into(),
            archive.as_os_str().into(),
            "--dry-run".into(),
            "--path".into(),
            game.path.clone().into_os_string(),
        ]);
        PlanDocument::decode(self.call(&args)?)
    }

    pub fn review(&self, game: &Game, source: &Path) -> Result<Review> {
        let archive =
            fs::canonicalize(source).context("Choose an existing local ZIP or 7z archive")?;
        let extension = archive
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or_default();
        if !["zip", "7z"].contains(&extension.to_ascii_lowercase().as_str()) {
            bail!("Choose a local ZIP or 7z archive");
        }
        let digest = digest(&archive)?;
        self.call(&["inspect".into(), archive.clone().into_os_string()])?;
        let plan = self.preview(game, &archive)?;
        if digest != self::digest(&archive)? {
            bail!("Archive changed during review. Review again");
        }
        Ok(Review {
            game: game.clone(),
            archive,
            digest,
            plan,
        })
    }

    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "Only the backend contract test uses the one-shot install helper; the desktop commits through call_with_progress"
        )
    )]
    pub fn install(&self, review: &Review) -> Result<Value> {
        if !review.plan.reviewable() {
            bail!("Plan is blocked. Resolve blockers and review again");
        }
        if digest(&review.archive)? != review.digest {
            bail!("Archive changed since review. Review again");
        }
        let fresh = self.preview(&review.game, &review.archive)?;
        if !fresh.same_review(&review.plan) || digest(&review.archive)? != review.digest {
            bail!("Installation plan or archive changed. Review again");
        }
        let mut args = self.selected(&review.game)?;
        args.extend([
            "install".into(),
            review.archive.clone().into_os_string(),
            "--yes".into(),
            "--review".into(),
            review.plan.review_identity.clone().into(),
            "--path".into(),
            review.game.path.clone().into_os_string(),
        ]);
        Ok(self.call(&args)?)
    }

    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "Only the backend contract test uses the one-shot uninstall helper; the desktop commits through call_with_progress"
        )
    )]
    pub fn uninstall(&self, game: &Game, id: &str) -> Result<Value> {
        let packages = self.read(game, "list")?;
        if !packages
            .as_array()
            .is_some_and(|items| items.iter().any(|p| p["id"].as_str() == Some(id)))
        {
            bail!("Package selection changed. Refresh owned packages");
        }
        let mut args = self.selected(game)?;
        args.extend([
            "uninstall".into(),
            id.into(),
            "--yes".into(),
            "--path".into(),
            game.path.clone().into_os_string(),
        ]);
        Ok(self.call(&args)?)
    }
}

const GLOBAL_VALUE_FLAGS: [&str; 7] = [
    "--game",
    "--state-dir",
    "--data-dir",
    "--module-dir",
    "--module-src",
    "--src",
    "--progress",
];

fn safe_log_details(operation: &str, error: &BackendError) -> String {
    let raw = if operation == "auth" {
        error.to_string()
    } else {
        error.log_details().to_owned()
    };
    redact_env_secret(&raw, std::env::var("MODN_NEXUS_API_KEY").ok().as_deref())
}

fn redact_env_secret(text: &str, secret: Option<&str>) -> String {
    match secret.filter(|value| !value.is_empty()) {
        Some(secret) => text.replace(secret, "[REDACTED]"),
        None => text.to_owned(),
    }
}

fn operation(args: &[OsString]) -> String {
    let mut skip_value = false;
    for arg in args {
        let arg = arg.to_string_lossy();
        if skip_value {
            skip_value = false;
            continue;
        }
        if arg.starts_with('-') {
            skip_value = GLOBAL_VALUE_FLAGS.contains(&arg.as_ref());
            continue;
        }
        return arg.into_owned();
    }
    "unknown".to_owned()
}

fn digest(path: &Path) -> Result<Vec<u8>> {
    let mut file = fs::File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > ARCHIVE_LIMIT {
        bail!("Choose a regular archive file no larger than 4 GiB");
    }
    let mut total = 0_u64;
    let mut hash = Hasher::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        total += count as u64;
        if total > ARCHIVE_LIMIT {
            bail!("Archive grew beyond the 4 GiB review limit");
        }
        hash.update(&buffer[..count]);
    }
    Ok(hash.finalize().as_bytes().to_vec())
}

#[cfg(test)]
#[path = "backend/tests.rs"]
mod tests;
