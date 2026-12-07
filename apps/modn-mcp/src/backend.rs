mod state;

use crate::config::Config;
use crate::progress::{EventKind, Reporter};
use anyhow::{anyhow, Context, Result};
use serde_json::Value;
#[cfg(test)]
pub(crate) use state::RunPhase;
#[cfg(not(test))]
use state::RunPhase;
use state::{build_completion, LineReader, StderrLine, StderrState, StdoutState};
use std::ffi::OsString;
use std::process::{ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;

pub const OUTPUT_LIMIT: usize = 256 * 1024;
pub const PROGRESS_CHANNEL_CAPACITY: usize = 64;
pub const PROGRESS_EVENT_LIMIT: usize = 256;
const RESERVED_SLOTS: usize = 2;
const STDOUT_CHUNK_BYTES: usize = 8 * 1024;

struct ChildGuard {
    child: Option<Child>,
    kill_on_drop: Arc<AtomicBool>,
}

impl ChildGuard {
    fn new(child: Child) -> Self {
        Self {
            child: Some(child),
            kill_on_drop: Arc::new(AtomicBool::new(true)),
        }
    }

    async fn wait(&mut self) -> std::io::Result<ExitStatus> {
        match self.child.as_mut() {
            Some(child) => child.wait().await,
            None => unreachable!("wait called without child"),
        }
    }

    async fn terminate(&mut self) {
        if !self.kill_on_drop.load(Ordering::SeqCst) {
            return;
        }
        if let Some(mut child) = self.child.take() {
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if self.kill_on_drop.load(Ordering::SeqCst) {
            if let Some(child) = &mut self.child {
                let _ = child.start_kill();
            }
        }
    }
}

pub struct Completion {
    pub result: Result<Value>,
    pub committed: bool,
    pub cancelled: bool,
}

pub struct Channels {
    pub notifications: mpsc::Sender<Value>,
    pub cancellation: mpsc::Receiver<()>,
}

pub async fn run(
    config: &Config,
    arguments: &[OsString],
    token: Option<Value>,
    channels: Channels,
) -> Completion {
    supervised(config, arguments, token, channels).await
}

fn spawn_backend(config: &Config, arguments: &[OsString]) -> Result<ChildGuard> {
    config.check_state()?;
    let parent = config.state.parent().context("state parent missing")?;
    let mut command = Command::new(&config.backend);
    command
        .args(["--json", "--progress", "json", "--state-dir"])
        .arg(&config.state)
        .args(arguments)
        .env_clear()
        .env("LOCALAPPDATA", parent)
        .env("XDG_STATE_HOME", parent)
        .current_dir(&config.state)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    if let Some(system_root) = std::env::var_os("SystemRoot") {
        command.env("SystemRoot", system_root);
    }
    let child = command.spawn().context("backend could not start")?;
    Ok(ChildGuard::new(child))
}

fn forward_notification(
    notifications: &mpsc::Sender<Value>,
    kind: EventKind,
    notification: Option<Value>,
    forwarded_progress: &mut usize,
) {
    let Some(notification) = notification else {
        return;
    };
    match kind {
        EventKind::Commit | EventKind::Result => {
            let _ = notifications.try_send(notification);
        }
        EventKind::Progress => {
            if *forwarded_progress < PROGRESS_EVENT_LIMIT
                && notifications.capacity() > RESERVED_SLOTS
                && notifications.try_send(notification).is_ok()
            {
                *forwarded_progress += 1;
            }
        }
    }
}

async fn supervised(
    config: &Config,
    arguments: &[OsString],
    token: Option<Value>,
    channels: Channels,
) -> Completion {
    let mut child_guard = match spawn_backend(config, arguments) {
        Ok(guard) => guard,
        Err(error) => {
            return Completion {
                result: Err(error),
                committed: false,
                cancelled: false,
            };
        }
    };
    let (Some(mut stdin), Some(mut stdout), Some(stderr)) = (
        child_guard
            .child
            .as_mut()
            .and_then(|child| child.stdin.take()),
        child_guard
            .child
            .as_mut()
            .and_then(|child| child.stdout.take()),
        child_guard
            .child
            .as_mut()
            .and_then(|child| child.stderr.take()),
    ) else {
        child_guard.terminate().await;
        return Completion {
            result: Err(anyhow!("backend stdio missing")),
            committed: false,
            cancelled: false,
        };
    };
    let mut stderr = LineReader::new(BufReader::new(stderr));
    let mut reporter = Reporter::new(token);
    let notifications = channels.notifications;
    let mut cancellation = channels.cancellation;
    let kill_flag = Arc::clone(&child_guard.kill_on_drop);
    let mut phase = RunPhase::Running;
    let mut stdout_state = StdoutState::Reading(Vec::new());
    let mut stderr_state = StderrState::Reading;
    let mut stdin_open = true;
    let mut exited = false;
    let mut wait_error: Option<anyhow::Error> = None;
    let mut pre_commit_failure: Option<anyhow::Error> = None;
    let mut stderr_bytes = 0usize;
    let mut forwarded_progress = 0usize;
    let mut chunk = [0u8; STDOUT_CHUNK_BYTES];
    let deadline = tokio::time::Instant::now() + Duration::from_secs(config.timeout_seconds);

    loop {
        if !stdout_state.is_open() && !stderr_state.is_open() && exited {
            break;
        }
        tokio::select! {
            read = stdout.read(&mut chunk), if stdout_state.is_open() => match read {
                Ok(0) => {
                    stdout_state = match std::mem::replace(&mut stdout_state, StdoutState::Overflowed) {
                        StdoutState::Reading(bytes) => StdoutState::Finished(bytes),
                        StdoutState::DrainingOverflow | StdoutState::Overflowed => StdoutState::Overflowed,
                        other => other,
                    };
                }
                Ok(count) => {
                    if let StdoutState::Reading(bytes) = &mut stdout_state {
                        if bytes.len() + count > OUTPUT_LIMIT {
                            stdout_state = StdoutState::DrainingOverflow;
                            if phase.may_kill() {
                                pre_commit_failure = Some(anyhow!("backend output exceeds limit"));
                                break;
                            }
                        } else {
                            bytes.extend_from_slice(&chunk[..count]);
                        }
                    }
                }
                Err(error) => {
                    let error = anyhow::Error::from(error);
                    if phase.may_kill() {
                        pre_commit_failure = Some(error);
                        break;
                    }
                    stdout_state = StdoutState::Failed(error);
                }
            },
            line = stderr.next_line(), if stderr_state.is_open() => match line {
                Ok(None) => {
                    stderr_state = match stderr_state {
                        StderrState::DrainingOverflow => StderrState::Overflowed,
                        _ => StderrState::Finished,
                    };
                }
                Ok(Some(StderrLine::Oversized)) => {
                    stderr_state = StderrState::DrainingOverflow;
                    if phase.may_kill() {
                        pre_commit_failure = Some(anyhow!("backend output exceeds limit"));
                        break;
                    }
                }
                Ok(Some(StderrLine::Text(line))) => {
                    if let Some(observation) = reporter.observe(&line) {
                        if observation.kind == EventKind::Commit {
                            phase.mark_committed();
                            kill_flag.store(false, Ordering::SeqCst);
                        }
                        forward_notification(
                            &notifications,
                            observation.kind,
                            observation.notification,
                            &mut forwarded_progress,
                        );
                    } else if matches!(stderr_state, StderrState::Reading) {
                        stderr_bytes += line.len() + 1;
                        if stderr_bytes > OUTPUT_LIMIT {
                            stderr_state = StderrState::DrainingOverflow;
                            if phase.may_kill() {
                                pre_commit_failure = Some(anyhow!("backend output exceeds limit"));
                                break;
                            }
                        }
                    }
                }
                Err(error) => {
                    if phase.may_kill() {
                        pre_commit_failure = Some(error);
                        break;
                    }
                    stderr_state = StderrState::Failed(error);
                }
            },
            signal = cancellation.recv(), if stdin_open => {
                stdin_open = false;
                if signal.is_some() {
                    phase.mark_cancelling();
                    let _ = stdin.write_all(b"cancel\n").await;
                    let _ = stdin.flush().await;
                }
            },
            result = child_guard.wait(), if !exited => {
                exited = true;
                match result {
                    Ok(status) => {
                        phase.mark_exited(status);
                        kill_flag.store(false, Ordering::SeqCst);
                    }
                    Err(error) => {
                        let error = anyhow::Error::from(error);
                        if phase.may_kill() {
                            pre_commit_failure = Some(error);
                            break;
                        }
                        wait_error = Some(error);
                    }
                }
            },
            () = tokio::time::sleep_until(deadline), if phase.may_kill() => {
                pre_commit_failure = Some(anyhow!("backend execution timed out"));
                break;
            }
        }
    }

    if let Some(error) = pre_commit_failure {
        child_guard.terminate().await;
        return Completion {
            result: Err(error),
            committed: phase.is_committed() || reporter.is_committed(),
            cancelled: reporter.is_cancelled(),
        };
    }

    build_completion(phase, &reporter, stdout_state, stderr_state, wait_error)
}
