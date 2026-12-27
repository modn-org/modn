//!
//! Git writes progress and remote messages to its error stream. A hostile

use super::tree::TreeError;
use crate::process;
use crate::progress::CancellationToken;
use std::io;
use std::process::{Command, ExitStatus};
use std::time::Duration;

pub(crate) use crate::process::OUTPUT_TAIL_LIMIT;

const LOW_SPEED_MARKERS: [&[u8]; 2] = [b"operation too slow", b"bytes/sec transferred"];

pub(crate) const FETCH_DEADLINE: Duration = Duration::from_secs(15 * 60);

#[derive(Debug)]
pub(crate) enum RunError {
    Cancelled,
    Timeout,
    Tree(TreeError),
    Io(io::Error),
}

pub(crate) struct GitOutput {
    pub(crate) status: ExitStatus,
    #[expect(
        dead_code,
        reason = "the runner keeps both piped streams bounded, including stdout"
    )]
    pub(crate) stdout: Vec<u8>,
    pub(crate) stderr: Vec<u8>,
    pub(crate) truncated: bool,
    pub(crate) low_speed: bool,
}

impl GitOutput {
    pub(crate) fn success(&self) -> bool {
        self.status.success()
    }

    pub(crate) fn error_text(&self) -> String {
        if !self.truncated {
            return String::from_utf8_lossy(&self.stderr).trim().to_owned();
        }
        let mut text = format!(
            "Git output exceeded the {OUTPUT_TAIL_LIMIT}-byte limit; showing the kept tail\n"
        );
        text.push_str(&kept_text(&self.stderr));
        text
    }
}

pub(crate) fn run(
    mut command: Command,
    token: &CancellationToken,
    deadline: Duration,
) -> Result<GitOutput, RunError> {
    let output = process::run_with_markers(&mut command, token, deadline, &LOW_SPEED_MARKERS)
        .map_err(git_error)?;
    Ok(GitOutput {
        status: output.status,
        stdout: output.stdout,
        stderr: output.stderr,
        truncated: output.stdout_truncated || output.stderr_truncated,
        low_speed: output.stderr_marker_found,
    })
}

fn git_error(error: process::RunError) -> RunError {
    match error {
        process::RunError::Spawn(error) | process::RunError::Io { error, .. } => {
            RunError::Io(error)
        }
        process::RunError::Cancelled(_) => RunError::Cancelled,
        process::RunError::Timeout(_) => RunError::Timeout,
        process::RunError::Tree(error) => RunError::Tree(error),
    }
}

fn kept_text(bytes: &[u8]) -> String {
    let start = bytes
        .iter()
        .position(|byte| byte & 0xc0 != 0x80)
        .unwrap_or(bytes.len());
    let text = String::from_utf8_lossy(&bytes[start..]).into_owned();
    if text.len() <= OUTPUT_TAIL_LIMIT {
        return text;
    }
    let mut end = OUTPUT_TAIL_LIMIT;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

#[cfg(test)]
mod tests;
