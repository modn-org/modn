#[path = "backend/error.rs"]
pub(crate) mod error;
#[path = "backend/failure_log.rs"]
pub(crate) mod failure_log;
#[path = "backend/inactivity.rs"]
mod inactivity;
#[path = "backend/plan.rs"]
mod plan;
#[path = "backend/progress.rs"]
mod progress;

pub(crate) use error::{BackendError, BackendErrorKind};
pub(crate) use plan::PlanDocument;
pub(crate) use progress::{CancelToken, ProgressEvent};

use anyhow::{Context, Result, bail};
use blake3::Hasher;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

pub(crate) const OUTPUT_LIMIT: u64 = 1024 * 1024;
const ARCHIVE_LIMIT: u64 = 4 * 1024 * 1024 * 1024;
static SEQUENCE: AtomicU64 = AtomicU64::new(1);

pub(crate) const DEFAULT_THEME_FLAG: &str = "--default-theme";
/// Launch flags that change the `nxm://` handler and take no value (#247).
pub(crate) const NXM_HANDLER_FLAGS: [&str; 2] =
    ["--register-nxm-handler", "--unregister-nxm-handler"];

/// A clicked `nxm://` link that Windows appends to the launch arguments (#247).
fn is_nxm_link(value: &str) -> bool {
    value
        .get(..6)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("nxm://"))
}

pub(crate) fn has_default_theme_flag(args: &[OsString]) -> bool {
    args.iter()
        .any(|arg| arg.as_os_str() == OsStr::new(DEFAULT_THEME_FLAG))
}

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
    pub fn from_args() -> Result<Self> {
        Self::parse_args(std::env::args_os().skip(1))
    }

    fn parse_args<I>(args: I) -> Result<Self>
    where
        I: IntoIterator<Item = OsString>,
    {
        let mut args = args.into_iter();
        let mut result = Self {
            binary: PathBuf::new(),
            state: PathBuf::new(),
            data: None,
            modules: None,
            evidence: None,
            inactivity_timeout: None,
        };
        while let Some(flag) = args.next() {
            if flag.as_os_str() == OsStr::new(DEFAULT_THEME_FLAG)
                || flag.to_str().is_some_and(is_nxm_link)
                || flag
                    .to_str()
                    .is_some_and(|flag| NXM_HANDLER_FLAGS.contains(&flag))
            {
                continue;
            }
            let value = PathBuf::from(
                args.next()
                    .context("Each option requires an absolute path")?,
            );
            if !value.is_absolute() {
                bail!("Configuration paths must be absolute");
            }
            match flag.to_str() {
                Some("--backend") => result.binary = fs::canonicalize(value)?,
                Some("--state-dir") => result.state = value,
                Some("--data-dir") => result.data = Some(value),
                Some("--module-dir") => result.modules = Some(fs::canonicalize(value)?),
                Some("--evidence-dir") => result.evidence = Some(value),
                _ => bail!(
                    "Unknown option. Use --backend EXE --state-dir DIR; optional --data-dir, --module-dir, --evidence-dir, --default-theme, --register-nxm-handler, --unregister-nxm-handler"
                ),
            }
        }
        if !result.binary.is_file() || !result.state.is_absolute() {
            bail!(
                "Launch with --backend <absolute modn.exe> --state-dir <absolute manager directory>"
            );
        }
        #[cfg(windows)]
        if !result
            .binary
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
        {
            bail!("The fixed Windows backend must be an .exe file");
        }
        Ok(result)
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

    pub fn call_with_progress(
        &self,
        args: &[OsString],
        cancel: &CancelToken,
        on_event: &mut dyn FnMut(ProgressEvent),
    ) -> Result<Value, BackendError> {
        progress::call(self, args, cancel, on_event)
            .inspect_err(|error| self.log_error(args, error))
    }

    pub fn call_with_inactivity_timeout(&self, args: &[OsString]) -> Result<Value, BackendError> {
        inactivity::call(self, args).inspect_err(|error| self.log_error(args, error))
    }

    pub fn call(&self, args: &[OsString]) -> Result<Value> {
        self.call_unlogged(args).inspect_err(|error| {
            let details = format!("{error:#}");
            if !failure_log::logged_by_cli(&details) {
                let code = if details.contains("Backend exceeded 60 seconds") {
                    "BACKEND_TIMEOUT"
                } else {
                    "BACKEND_FAILED"
                };
                failure_log::record(&self.state, code, &operation(args), &details);
            }
        })
    }

    fn log_error(&self, args: &[OsString], error: &BackendError) {
        let code = match (error.kind(), error.code()) {
            (BackendErrorKind::Cancelled, _) | (BackendErrorKind::Refused, Some(_)) => return,
            (BackendErrorKind::Timeout, _) => "BACKEND_TIMEOUT",
            (_, Some(code)) => code,
            (_, None) => "BACKEND_FAILED",
        };
        failure_log::record(&self.state, code, &operation(args), &error.to_string());
    }

    fn call_unlogged(&self, args: &[OsString]) -> Result<Value> {
        let mut child = progress::spawn(self, args, Stdio::null())
            .context("Cannot start configured backend. Check its path and permissions")?;
        let stdout = child.stdout.take().context("Missing backend stdout")?;
        let stderr = child.stderr.take().context("Missing backend stderr")?;
        let (tx, rx) = mpsc::channel();
        for (is_error, pipe) in [
            (false, Box::new(stdout) as Box<dyn Read + Send>),
            (true, Box::new(stderr)),
        ] {
            let tx = tx.clone();
            thread::spawn(move || {
                let mut bytes = Vec::new();
                let read = pipe.take(OUTPUT_LIMIT + 1).read_to_end(&mut bytes);
                let _ = tx.send((is_error, bytes, read));
            });
        }
        drop(tx);
        let start = Instant::now();
        let mut streams = [None, None];
        let status = loop {
            while let Ok((error, bytes, read)) = rx.try_recv() {
                if read.is_err() || bytes.len() as u64 > OUTPUT_LIMIT {
                    let _ = child.kill();
                    let _ = child.wait();
                    bail!(
                        "Backend output exceeded its bound or could not be read. Check CLI doctor and recover before retrying writes"
                    );
                }
                streams[usize::from(error)] = Some(bytes);
            }
            match child.try_wait() {
                Ok(Some(status)) if streams.iter().all(Option::is_some) => break status,
                Ok(_) => {}
                Err(error) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(error.into());
                }
            }
            if start.elapsed() > Duration::from_secs(60) {
                let _ = child.kill();
                let _ = child.wait();
                bail!(
                    "Backend exceeded 60 seconds. A write may need recovery. Run CLI doctor and recover before retrying"
                );
            }
            thread::sleep(Duration::from_millis(20));
        };
        let stdout = String::from_utf8_lossy(streams[0].as_deref().unwrap_or_default());
        let stderr = String::from_utf8_lossy(streams[1].as_deref().unwrap_or_default());
        if let Some(folder) = &self.evidence {
            fs::create_dir_all(folder).context("Backend finished, but evidence storage failed. A write may have completed; check CLI inventory and doctor")?;
            let record = serde_json::json!({"binary": self.binary, "args": args.iter().map(|arg| arg.to_string_lossy()).collect::<Vec<_>>(), "exit": status.code(), "stdout": stdout, "stderr": stderr});
            fs::write(
                folder.join(format!(
                    "backend-{:04}.json",
                    SEQUENCE.fetch_add(1, Ordering::Relaxed)
                )),
                serde_json::to_vec_pretty(&record)?,
            ).context("Backend finished, but evidence recording failed. A write may have completed; check CLI inventory and doctor")?;
        }
        if !status.success() {
            bail!(
                "Backend refused (exit {status}): {stderr}\n{stdout}\nResolve this in the CLI, then review again."
            );
        }
        serde_json::from_str(&stdout)
            .context("Backend returned invalid JSON; verify the configured CLI version")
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
        self.call(&args)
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
        self.call(&args)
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
        self.call(&args)
    }
}

/// The global CLI options that take a value; the value is not a subcommand.
const GLOBAL_VALUE_FLAGS: [&str; 7] = [
    "--game",
    "--state-dir",
    "--data-dir",
    "--module-dir",
    "--module-src",
    "--src",
    "--progress",
];

/// The CLI subcommand that `args` run, for the diagnostics log.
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
