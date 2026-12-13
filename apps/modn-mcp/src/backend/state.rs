use super::OUTPUT_LIMIT;
use crate::progress::Reporter;
use anyhow::{anyhow, Context, Result};
use modn_cli_protocol::{ExecPhase, LineSplitter, SplitLine};
use serde_json::Value;
use std::collections::VecDeque;
use std::process::ExitStatus;
use tokio::io::{AsyncBufRead, AsyncBufReadExt};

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
    splitter: LineSplitter,
    queued: VecDeque<SplitLine>,
    eof: bool,
}

impl<R: AsyncBufRead + Unpin> LineReader<R> {
    pub(super) fn new(reader: R) -> Self {
        Self {
            reader,
            splitter: LineSplitter::new(OUTPUT_LIMIT),
            queued: VecDeque::new(),
            eof: false,
        }
    }

    pub(super) async fn next_line(&mut self) -> Result<Option<StderrLine>> {
        loop {
            if let Some(line) = self.queued.pop_front() {
                return Ok(Some(match line {
                    SplitLine::Line(bytes) => {
                        StderrLine::Text(String::from_utf8_lossy(&bytes).into_owned())
                    }
                    SplitLine::Oversized => StderrLine::Oversized,
                }));
            }
            if self.eof {
                return Ok(None);
            }
            let fetched = {
                let available = self.reader.fill_buf().await?;
                if available.is_empty() {
                    None
                } else {
                    Some((self.splitter.feed(available), available.len()))
                }
            };
            match fetched {
                None => {
                    self.eof = true;
                    return Ok(self.splitter.finish().map(|bytes| {
                        StderrLine::Text(String::from_utf8_lossy(&bytes).into_owned())
                    }));
                }
                Some((events, consumed)) => {
                    self.reader.consume(consumed);
                    self.queued.extend(events);
                }
            }
        }
    }
}

pub(super) fn build_completion(
    phase: ExecPhase,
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
