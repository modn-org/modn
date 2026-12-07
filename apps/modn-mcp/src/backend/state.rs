use super::OUTPUT_LIMIT;
use crate::progress::Reporter;
use anyhow::{anyhow, Context, Result};
use serde_json::Value;
use std::process::ExitStatus;
use tokio::io::{AsyncBufRead, AsyncBufReadExt};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunPhase {
    Running,
    Cancelling,
    Committed,
    Exited { status: ExitStatus, committed: bool },
}

impl RunPhase {
    pub(crate) fn mark_cancelling(&mut self) {
        if matches!(self, Self::Running) {
            *self = Self::Cancelling;
        }
    }

    pub(crate) fn mark_committed(&mut self) {
        match self {
            Self::Running | Self::Cancelling => *self = Self::Committed,
            Self::Committed => {}
            Self::Exited { committed, .. } => *committed = true,
        }
    }

    pub(crate) fn mark_exited(&mut self, status: ExitStatus) {
        let committed = self.is_committed();
        *self = Self::Exited { status, committed };
    }

    pub(crate) fn is_committed(self) -> bool {
        matches!(
            self,
            Self::Committed
                | Self::Exited {
                    committed: true,
                    ..
                }
        )
    }

    pub(crate) fn may_kill(self) -> bool {
        matches!(self, Self::Running | Self::Cancelling)
    }

    pub(crate) fn exit_status(self) -> Option<ExitStatus> {
        match self {
            Self::Exited { status, .. } => Some(status),
            _ => None,
        }
    }
}

pub(super) enum StdoutState {
    Reading(Vec<u8>),
    DrainingOverflow,
    Finished(Vec<u8>),
    Overflowed,
    Failed(anyhow::Error),
}

impl StdoutState {
    pub(super) fn is_open(&self) -> bool {
        matches!(self, Self::Reading(_) | Self::DrainingOverflow)
    }
}

pub(super) enum StderrState {
    Reading,
    DrainingOverflow,
    Finished,
    Overflowed,
    Failed(anyhow::Error),
}

impl StderrState {
    pub(super) fn is_open(&self) -> bool {
        matches!(self, Self::Reading | Self::DrainingOverflow)
    }
}

pub(super) enum StderrLine {
    Text(String),
    Oversized,
}

pub(super) struct LineReader<R> {
    reader: R,
    buffer: Vec<u8>,
    discarding: bool,
    eof: bool,
}

impl<R: AsyncBufRead + Unpin> LineReader<R> {
    pub(super) fn new(reader: R) -> Self {
        Self {
            reader,
            buffer: Vec::new(),
            discarding: false,
            eof: false,
        }
    }

    pub(super) async fn next_line(&mut self) -> Result<Option<StderrLine>> {
        if self.eof {
            return Ok(None);
        }
        loop {
            let available = self.reader.fill_buf().await?;
            if available.is_empty() {
                self.eof = true;
                if self.discarding {
                    self.discarding = false;
                    return Ok(None);
                }
                if self.buffer.is_empty() {
                    return Ok(None);
                }
                return Ok(Some(StderrLine::Text(self.take_line())));
            }
            if let Some(index) = available.iter().position(|byte| *byte == b'\n') {
                if self.discarding {
                    self.reader.consume(index + 1);
                    self.discarding = false;
                    continue;
                }
                if self.buffer.len() + index > OUTPUT_LIMIT {
                    self.buffer.clear();
                    self.reader.consume(index + 1);
                    return Ok(Some(StderrLine::Oversized));
                }
                self.buffer.extend_from_slice(&available[..index]);
                self.reader.consume(index + 1);
                return Ok(Some(StderrLine::Text(self.take_line())));
            }
            let length = available.len();
            if !self.discarding {
                if self.buffer.len() + length > OUTPUT_LIMIT {
                    self.buffer.clear();
                    self.discarding = true;
                    self.reader.consume(length);
                    return Ok(Some(StderrLine::Oversized));
                }
                self.buffer.extend_from_slice(available);
            }
            self.reader.consume(length);
        }
    }

    fn take_line(&mut self) -> String {
        let mut bytes = std::mem::take(&mut self.buffer);
        if bytes.last() == Some(&b'\r') {
            bytes.pop();
        }
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

pub(super) fn build_completion(
    phase: RunPhase,
    reporter: &Reporter,
    stdout_state: StdoutState,
    stderr_state: StderrState,
    wait_error: Option<anyhow::Error>,
) -> super::Completion {
    let committed = phase.is_committed() || reporter.is_committed();
    let cancelled = reporter.is_cancelled();
    let status = phase.exit_status();
    let result = if committed {
        finish_committed(status, wait_error, stdout_state, stderr_state)
    } else {
        finish_pre_commit(status, wait_error, stdout_state, stderr_state)
    };
    super::Completion {
        result,
        committed,
        cancelled,
    }
}

fn finish_committed(
    status: Option<ExitStatus>,
    wait_error: Option<anyhow::Error>,
    stdout_state: StdoutState,
    stderr_state: StderrState,
) -> Result<Value> {
    if let Some(error) = wait_error {
        return Err(anyhow!("OUTPUT_AFTER_COMMIT: {error} after commit"));
    }
    let Some(status) = status else {
        return Err(anyhow!(
            "OUTPUT_AFTER_COMMIT: backend did not report an exit status after commit"
        ));
    };
    if !status.success() {
        return Err(anyhow!(
            "backend failed with exit {} after commit",
            status.code().unwrap_or(-1)
        ));
    }
    match stderr_state {
        StderrState::Overflowed | StderrState::DrainingOverflow => {
            return Err(anyhow!(
                "OUTPUT_AFTER_COMMIT: backend output exceeds limit after commit"
            ));
        }
        StderrState::Failed(error) => {
            return Err(anyhow!("OUTPUT_AFTER_COMMIT: {error} after commit"));
        }
        StderrState::Finished | StderrState::Reading => {}
    }
    match stdout_state {
        StdoutState::Finished(bytes) => serde_json::from_slice(&bytes).map_err(|_| {
            anyhow!("OUTPUT_AFTER_COMMIT: backend returned invalid JSON after commit")
        }),
        StdoutState::Overflowed | StdoutState::DrainingOverflow => Err(anyhow!(
            "OUTPUT_AFTER_COMMIT: backend output exceeds limit after commit"
        )),
        StdoutState::Failed(error) => Err(anyhow!("OUTPUT_AFTER_COMMIT: {error} after commit")),
        StdoutState::Reading(_) => Err(anyhow!(
            "OUTPUT_AFTER_COMMIT: backend stdout incomplete after commit"
        )),
    }
}

fn finish_pre_commit(
    status: Option<ExitStatus>,
    wait_error: Option<anyhow::Error>,
    stdout_state: StdoutState,
    stderr_state: StderrState,
) -> Result<Value> {
    if let Some(error) = wait_error {
        return Err(error);
    }
    let status = status.context("backend did not report an exit status")?;
    match stderr_state {
        StderrState::Overflowed | StderrState::DrainingOverflow => {
            return Err(anyhow!("backend output exceeds limit"));
        }
        StderrState::Failed(error) => return Err(error),
        StderrState::Finished | StderrState::Reading => {}
    }
    let bytes = match stdout_state {
        StdoutState::Finished(bytes) => bytes,
        StdoutState::Overflowed | StdoutState::DrainingOverflow => {
            return Err(anyhow!("backend output exceeds limit"));
        }
        StdoutState::Failed(error) => return Err(error),
        StdoutState::Reading(_) => return Err(anyhow!("backend stdout missing")),
    };
    if status.success() {
        serde_json::from_slice(&bytes).context("backend returned invalid JSON")
    } else {
        Err(anyhow!(
            "backend failed with exit {}",
            status.code().unwrap_or(-1)
        ))
    }
}
