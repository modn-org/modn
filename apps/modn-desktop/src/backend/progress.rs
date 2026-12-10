use super::error::BackendError;
use super::{Backend, OUTPUT_LIMIT, SEQUENCE};
use serde::Serialize;
use serde_json::Value;
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::process::{ChildStdin, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

#[path = "progress/outcome.rs"]
mod outcome;
#[path = "progress/phase.rs"]
mod phase;
#[path = "progress/spawn.rs"]
mod spawn;
#[path = "progress/streams.rs"]
mod streams;

pub(super) use outcome::{CommittedOutcome, committed_outcome};
use phase::{ExecPhase, KillReason};
use spawn::spawn;
use streams::{StderrItem, StdoutItem, read_stderr, read_stdout};

pub(super) const DEFAULT_INACTIVITY_TIMEOUT: Duration = Duration::from_secs(120);
pub(super) const FIXED_DEADLINE: Duration = Duration::from_secs(60);
pub(super) const EOF_GRACE: Duration = Duration::from_millis(250);
const CANCEL_GRACE: Duration = Duration::from_secs(15);
const POLL_INTERVAL: Duration = Duration::from_millis(20);
const DIAGNOSTIC_STDERR_LIMIT: usize = 16 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Deadline {
    Fixed(Duration),
    Inactivity(Duration),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CommitPolicy {
    None,
    StdoutStarted,
    ProgressCommitEvent,
}

pub(super) struct ProgressSink<'a> {
    pub(super) cancel: &'a CancelToken,
    pub(super) on_event: &'a mut dyn FnMut(ProgressEvent),
}

pub(super) struct ExecPolicy<'a> {
    pub(super) deadline: Deadline,
    pub(super) commit: CommitPolicy,
    /// After the child exits, wait at most this long for inherited pipe handles
    /// held by descendants to close. Without a bound, `exec` could wedge and
    /// keep `Busy > 0`, blocking window close.
    pub(super) eof_grace: Duration,
    pub(super) progress: Option<ProgressSink<'a>>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    #[must_use]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    #[must_use]
    pub(crate) fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct ProgressEvent {
    pub phase: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl ProgressEvent {
    fn parse(value: &Value) -> Option<Self> {
        let phase = value.get("phase")?.as_str()?.to_owned();
        Some(Self {
            phase,
            package: value
                .get("package")
                .and_then(Value::as_str)
                .map(str::to_owned),
            bytes: value.get("bytes").and_then(Value::as_u64),
            total: value.get("total").and_then(Value::as_u64),
            outcome: value
                .get("outcome")
                .and_then(Value::as_str)
                .map(str::to_owned),
            error: value
                .get("error")
                .and_then(Value::as_str)
                .map(str::to_owned),
        })
    }
}

pub(super) fn exec(
    backend: &Backend,
    args: &[OsString],
    mut policy: ExecPolicy<'_>,
) -> Result<Value, BackendError> {
    let mut argv = args.to_vec();
    let stdin_mode = if policy.progress.is_some() {
        argv.extend([OsString::from("--progress"), OsString::from("json")]);
        Stdio::piped()
    } else {
        Stdio::null()
    };
    let mut child = spawn(backend, &argv, stdin_mode).map_err(BackendError::spawn)?;
    let mut stdin = if policy.progress.is_some() {
        child.stdin.take()
    } else {
        None
    };
    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(BackendError::io("Missing backend pipes"));
    };
    if policy.progress.is_some() && stdin.is_none() {
        let _ = child.kill();
        let _ = child.wait();
        return Err(BackendError::io("Missing backend pipes"));
    }

    let start = Instant::now();
    let activity = Arc::new(AtomicU64::new(0));
    let raw_limit = if backend.evidence.is_some() {
        OUTPUT_LIMIT as usize
    } else {
        DIAGNOSTIC_STDERR_LIMIT
    };
    let (stderr_tx, stderr_rx) = mpsc::channel();
    let (stdout_tx, stdout_rx) = mpsc::channel();
    {
        let activity = Arc::clone(&activity);
        thread::spawn(move || read_stderr(stderr, stderr_tx, activity, start, raw_limit));
    }
    {
        let activity = Arc::clone(&activity);
        thread::spawn(move || read_stdout(stdout, stdout_tx, activity, start));
    }

    let mut phase = ExecPhase::new();
    let mut stderr_done = false;
    let mut stdout_done = false;
    let mut stdout_bytes = Vec::new();
    let mut stderr_raw = Vec::new();
    let mut stderr_failed = false;
    let mut stderr_truncated = false;
    let mut stdout_truncated = false;
    let mut stdout_failed = false;
    let mut error_code = None;
    let mut approval = None;
    let mut diagnostics = Vec::new();
    let mut exited_at = None;

    let status = loop {
        // Drain both streams before any deadline check. The readers touch
        // activity before they send a chunk, so a chunk that commits this
        // execution is observed before the inactivity deadline can fire.
        while let Ok(item) = stderr_rx.try_recv() {
            match item {
                StderrItem::Event(event) => {
                    if policy.commit == CommitPolicy::ProgressCommitEvent && event.phase == "commit"
                    {
                        phase.mark_committed();
                    }
                    if event.phase == "result"
                        && let Some(code) = &event.error
                    {
                        error_code = Some(code.clone());
                    }
                    if let Some(sink) = policy.progress.as_mut() {
                        (sink.on_event)(event);
                    }
                }
                StderrItem::Envelope(envelope) => {
                    error_code = Some(envelope.code);
                    approval = envelope.approval;
                    diagnostics = envelope.diagnostics;
                }
                StderrItem::Oversized => stderr_truncated = true,
                StderrItem::Done { raw, failed } => {
                    stderr_done = true;
                    stderr_raw = raw;
                    stderr_failed |= failed;
                }
            }
        }
        while let Ok(item) = stdout_rx.try_recv() {
            match item {
                StdoutItem::Chunk(bytes) => {
                    if policy.commit == CommitPolicy::StdoutStarted {
                        phase.mark_committed();
                    }
                    if !stdout_truncated {
                        stdout_bytes.extend_from_slice(&bytes);
                        if stdout_bytes.len() as u64 > OUTPUT_LIMIT {
                            stdout_truncated = true;
                            stdout_bytes.clear();
                        }
                    }
                }
                StdoutItem::Oversized => {
                    stdout_truncated = true;
                    stdout_bytes.clear();
                }
                StdoutItem::Done { failed } => {
                    stdout_done = true;
                    stdout_failed |= failed;
                }
            }
        }
        if let Some(sink) = policy.progress.as_ref()
            && sink.cancel.is_cancelled()
            && phase.request_user_cancel()
            && let Some(pipe) = stdin.as_mut()
        {
            send_cancel(pipe);
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if stdout_done && stderr_done {
                    break status;
                }
                let exited = *exited_at.get_or_insert_with(Instant::now);
                if exited.elapsed() >= policy.eof_grace {
                    break status;
                }
            }
            Ok(None) => {
                if phase.may_kill() {
                    match policy.deadline {
                        Deadline::Fixed(limit) => {
                            if start.elapsed() > limit {
                                kill_if_running(&mut child, &mut phase, KillReason::FixedDeadline);
                            }
                        }
                        Deadline::Inactivity(timeout) => {
                            let idle = start.elapsed().saturating_sub(Duration::from_millis(
                                activity.load(Ordering::Relaxed),
                            ));
                            if policy.progress.is_some() {
                                if idle >= timeout && phase.can_arm_timeout() {
                                    let arm = phase.arm_timeout(Instant::now() + CANCEL_GRACE);
                                    if arm && let Some(pipe) = stdin.as_mut() {
                                        send_cancel(pipe);
                                    }
                                }
                            } else if idle >= timeout {
                                kill_if_running(&mut child, &mut phase, KillReason::Timeout);
                            }
                        }
                    }
                }
                if phase.deadline_due(Instant::now()) {
                    kill_if_running(&mut child, &mut phase, KillReason::Timeout);
                }
                // The readers keep draining after an oversized stream, so this
                // kill is what stops an unbounded or unreadable writer before
                // the commit. Never kill after the commit event: the files are
                // installed and the result is recoverable.
                if phase.may_kill()
                    && (stdout_truncated || stderr_truncated || stdout_failed || stderr_failed)
                {
                    kill_if_running(&mut child, &mut phase, KillReason::Stream);
                }
            }
            Err(_) if phase.is_committed() => match child.wait() {
                Ok(status) => break status,
                Err(_) => return Err(BackendError::output_after_commit()),
            },
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(BackendError::io("Backend process state could not be read"));
            }
        }
        thread::sleep(POLL_INTERVAL);
    };
    drop(stdin);

    if phase.is_committed() {
        let _ = record_evidence(backend, args, status, &stdout_bytes, &stderr_raw);
    } else {
        record_evidence(backend, args, status, &stdout_bytes, &stderr_raw)?;
    }

    if phase.is_committed() {
        let stderr_lost = match policy.commit {
            CommitPolicy::ProgressCommitEvent => stderr_failed,
            CommitPolicy::StdoutStarted | CommitPolicy::None => false,
        };
        return match committed_outcome(
            status.success(),
            stdout_truncated || stdout_failed,
            stderr_lost,
        ) {
            CommittedOutcome::Refused => Err(BackendError::refused(
                status,
                error_code,
                approval,
                diagnostics,
                &stderr_raw,
            )),
            CommittedOutcome::OutputLost | CommittedOutcome::StreamLost => {
                Err(BackendError::output_after_commit())
            }
            CommittedOutcome::Readable => {
                let stdout = String::from_utf8_lossy(&stdout_bytes);
                serde_json::from_str(&stdout).map_err(|_| BackendError::output_after_commit())
            }
        };
    }

    match phase.kill_reason() {
        Some(KillReason::Stream) => return Err(BackendError::output()),
        Some(KillReason::UserCancel) => return Err(BackendError::cancelled()),
        Some(KillReason::Timeout | KillReason::FixedDeadline) => {
            return Err(timeout_error(policy.deadline));
        }
        None => {}
    }
    // A timeout cancel is not a timeout when the child finished on its own
    // with exit status 0 before the kill deadline: the operation succeeded.
    if phase.reports_timeout_without_kill(status.success()) {
        return Err(if phase.user_cancelled() {
            BackendError::cancelled()
        } else {
            timeout_error(policy.deadline)
        });
    }
    if stdout_truncated || stderr_truncated || stdout_failed || stderr_failed {
        return Err(BackendError::output());
    }
    if !status.success() {
        let cancelled = phase.user_cancelled()
            || policy
                .progress
                .as_ref()
                .is_some_and(|sink| sink.cancel.is_cancelled());
        if cancelled {
            return Err(BackendError::cancelled());
        }
        return Err(BackendError::refused(
            status,
            error_code,
            approval,
            diagnostics,
            &stderr_raw,
        ));
    }
    let stdout = String::from_utf8_lossy(&stdout_bytes);
    serde_json::from_str(&stdout).map_err(|_| BackendError::invalid_json())
}

fn kill_if_running(child: &mut std::process::Child, phase: &mut ExecPhase, reason: KillReason) {
    // Re-check just before the kill so an exit that landed between the poll and
    // the deadline is observed as an exit, not overridden as a timeout.
    match child.try_wait() {
        Ok(Some(_)) => {}
        _ => {
            let _ = child.kill();
            phase.mark_killed(reason);
        }
    }
}

fn timeout_error(deadline: Deadline) -> BackendError {
    match deadline {
        Deadline::Fixed(limit) => BackendError::fixed_timeout(limit),
        Deadline::Inactivity(timeout) => BackendError::timeout(timeout),
    }
}

fn record_evidence(
    backend: &Backend,
    args: &[OsString],
    status: ExitStatus,
    stdout: &[u8],
    stderr: &[u8],
) -> Result<(), BackendError> {
    let Some(folder) = &backend.evidence else {
        return Ok(());
    };
    fs::create_dir_all(folder).map_err(|_| {
        BackendError::io(
            "Backend finished, but evidence storage failed. A write may have completed; check CLI inventory and doctor",
        )
    })?;
    let record = serde_json::json!({
        "binary": backend.binary,
        "args": args.iter().map(|arg| arg.to_string_lossy()).collect::<Vec<_>>(),
        "exit": status.code(),
        "stdout": String::from_utf8_lossy(stdout),
        "stderr": String::from_utf8_lossy(stderr),
    });
    let payload = serde_json::to_vec_pretty(&record)
        .map_err(|_| BackendError::io("Backend finished, but evidence encoding failed"))?;
    fs::write(
        folder.join(format!(
            "backend-{:04}.json",
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        )),
        payload,
    )
    .map_err(|_| {
        BackendError::io(
            "Backend finished, but evidence recording failed. A write may have completed; check CLI inventory and doctor",
        )
    })
}

fn send_cancel(stdin: &mut ChildStdin) {
    let _ = stdin.write_all(b"cancel\n");
    let _ = stdin.flush();
}
