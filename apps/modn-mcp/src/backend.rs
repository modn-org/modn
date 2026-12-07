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
use tokio::io::{AsyncBufRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;

pub const OUTPUT_LIMIT: usize = 256 * 1024;
pub const PROGRESS_CHANNEL_CAPACITY: usize = 64;
pub const PROGRESS_EVENT_LIMIT: usize = 256;
const RESERVED_SLOTS: usize = 2;
const STDOUT_CHUNK_BYTES: usize = 8 * 1024;
const STDERR_DRAIN_IDLE: Duration = Duration::from_millis(25);
const STDERR_DRAIN_BUDGET: Duration = Duration::from_millis(200);
#[cfg(test)]
pub(crate) const STDERR_DRAIN_MAX_LINES: usize = 4096;
#[cfg(not(test))]
const STDERR_DRAIN_MAX_LINES: usize = 4096;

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

enum StderrReadOutcome {
    Continue,
    Overflow,
    Error(anyhow::Error),
}

struct StderrTracker {
    state: StderrState,
    diagnostic_bytes: usize,
    forwarded_progress: usize,
    reporter: Reporter,
    notifications: mpsc::Sender<Value>,
}

impl StderrTracker {
    fn new(token: Option<Value>, notifications: mpsc::Sender<Value>) -> Self {
        Self {
            state: StderrState::Reading,
            diagnostic_bytes: 0,
            forwarded_progress: 0,
            reporter: Reporter::new(token),
            notifications,
        }
    }

    fn apply_read(
        &mut self,
        line: Result<Option<StderrLine>>,
        phase: &mut RunPhase,
        kill_flag: &AtomicBool,
    ) -> StderrReadOutcome {
        match line {
            Ok(None) => {
                self.state = match self.state {
                    StderrState::DrainingOverflow => StderrState::Overflowed,
                    _ => StderrState::Finished,
                };
                StderrReadOutcome::Continue
            }
            Ok(Some(StderrLine::Oversized)) => {
                self.state = StderrState::DrainingOverflow;
                if phase.may_kill() {
                    StderrReadOutcome::Overflow
                } else {
                    StderrReadOutcome::Continue
                }
            }
            Ok(Some(StderrLine::Text(line))) => {
                if let Some(observation) = self.reporter.observe(&line) {
                    if observation.kind == EventKind::Commit {
                        phase.mark_committed();
                        kill_flag.store(false, Ordering::SeqCst);
                    }
                    forward_notification(
                        &self.notifications,
                        observation.kind,
                        observation.notification,
                        &mut self.forwarded_progress,
                    );
                    StderrReadOutcome::Continue
                } else if matches!(self.state, StderrState::Reading) {
                    self.diagnostic_bytes += line.len() + 1;
                    if self.diagnostic_bytes > OUTPUT_LIMIT {
                        self.state = StderrState::DrainingOverflow;
                        if phase.may_kill() {
                            StderrReadOutcome::Overflow
                        } else {
                            StderrReadOutcome::Continue
                        }
                    } else {
                        StderrReadOutcome::Continue
                    }
                } else {
                    StderrReadOutcome::Continue
                }
            }
            Err(error) => {
                if phase.may_kill() {
                    StderrReadOutcome::Error(error)
                } else {
                    self.state = StderrState::Failed(error);
                    StderrReadOutcome::Continue
                }
            }
        }
    }

    async fn drain_ready_before_kill<R: AsyncBufRead + Unpin>(
        &mut self,
        stderr: &mut LineReader<R>,
        phase: &mut RunPhase,
        kill_flag: &AtomicBool,
    ) {
        let budget_end = tokio::time::Instant::now() + STDERR_DRAIN_BUDGET;
        let mut drained = 0usize;
        while phase.may_kill() && self.state.is_open() && drained < STDERR_DRAIN_MAX_LINES {
            let remaining = budget_end.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                break;
            }
            let wait = STDERR_DRAIN_IDLE.min(remaining);
            let Ok(line) = tokio::time::timeout(wait, stderr.next_line()).await else {
                break;
            };
            drained += 1;
            match self.apply_read(line, phase, kill_flag) {
                StderrReadOutcome::Continue | StderrReadOutcome::Overflow => {}
                StderrReadOutcome::Error(_) => break,
            }
        }
    }
}

#[cfg(test)]
pub(crate) async fn next_stderr_line_is_oversized<R: AsyncBufRead + Unpin>(
    reader: R,
) -> Result<bool> {
    let mut line_reader = LineReader::new(reader);
    Ok(matches!(
        line_reader.next_line().await?,
        Some(StderrLine::Oversized)
    ))
}

#[cfg(test)]
pub(crate) async fn drain_stderr_for_test<R: AsyncBufRead + Unpin>(
    reader: R,
    token: Option<Value>,
    notifications: mpsc::Sender<Value>,
    phase: &mut RunPhase,
    kill_flag: &AtomicBool,
) -> bool {
    let mut line_reader = LineReader::new(reader);
    let mut tracker = StderrTracker::new(token, notifications);
    tracker
        .drain_ready_before_kill(&mut line_reader, phase, kill_flag)
        .await;
    tracker.reporter.is_committed()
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
    let mut stderr_tracker = StderrTracker::new(token, channels.notifications);
    let mut cancellation = channels.cancellation;
    let kill_flag = Arc::clone(&child_guard.kill_on_drop);
    let mut phase = RunPhase::Running;
    let mut stdout_state = StdoutState::Reading(Vec::new());
    let mut stdin_open = true;
    let mut exited = false;
    let mut wait_error: Option<anyhow::Error> = None;
    let mut pre_commit_failure: Option<anyhow::Error> = None;
    let mut chunk = [0u8; STDOUT_CHUNK_BYTES];
    let deadline = tokio::time::Instant::now() + Duration::from_secs(config.timeout_seconds);
    let deadline_sleep = tokio::time::sleep_until(deadline);
    tokio::pin!(deadline_sleep);

    loop {
        if !stdout_state.is_open() && !stderr_tracker.state.is_open() && exited {
            break;
        }
        tokio::select! {
            biased;
            signal = cancellation.recv(), if stdin_open => {
                stdin_open = false;
                if signal.is_some() {
                    phase.mark_cancelling();
                    let _ = stdin.write_all(b"cancel\n").await;
                    let _ = stdin.flush().await;
                }
            },
            () = &mut deadline_sleep, if phase.may_kill() => {
                stderr_tracker
                    .drain_ready_before_kill(&mut stderr, &mut phase, &kill_flag)
                    .await;
                if phase.may_kill() {
                    pre_commit_failure = Some(anyhow!("backend execution timed out"));
                    break;
                }
            },
            line = stderr.next_line(), if stderr_tracker.state.is_open() => {
                match stderr_tracker.apply_read(line, &mut phase, &kill_flag) {
                    StderrReadOutcome::Continue => {}
                    StderrReadOutcome::Overflow => {
                        if phase.may_kill() {
                            stderr_tracker
                                .drain_ready_before_kill(&mut stderr, &mut phase, &kill_flag)
                                .await;
                        }
                        if phase.may_kill() {
                            pre_commit_failure = Some(anyhow!("backend output exceeds limit"));
                            break;
                        }
                    }
                    StderrReadOutcome::Error(error) => {
                        pre_commit_failure = Some(error);
                        break;
                    }
                }
            },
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
                                stderr_tracker
                                    .drain_ready_before_kill(&mut stderr, &mut phase, &kill_flag)
                                    .await;
                            }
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
                        stderr_tracker
                            .drain_ready_before_kill(&mut stderr, &mut phase, &kill_flag)
                            .await;
                    }
                    if phase.may_kill() {
                        pre_commit_failure = Some(error);
                        break;
                    }
                    stdout_state = StdoutState::Failed(error);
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
                            stderr_tracker
                                .drain_ready_before_kill(&mut stderr, &mut phase, &kill_flag)
                                .await;
                        }
                        if phase.may_kill() {
                            pre_commit_failure = Some(error);
                            break;
                        }
                        wait_error = Some(error);
                    }
                }
            },
        }
    }

    if let Some(error) = pre_commit_failure {
        child_guard.terminate().await;
        return Completion {
            result: Err(error),
            committed: phase.is_committed() || stderr_tracker.reporter.is_committed(),
            cancelled: stderr_tracker.reporter.is_cancelled(),
        };
    }

    build_completion(
        phase,
        &stderr_tracker.reporter,
        stdout_state,
        stderr_tracker.state,
        wait_error,
    )
}
