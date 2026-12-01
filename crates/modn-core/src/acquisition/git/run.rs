//! Classify one Git child's bounded output.
//!
//! Git writes progress and remote messages to its error stream. A hostile
//! remote can keep that stream busy without limit, so the shared
//! [`crate::process`] runner drains both piped streams continuously and keeps
//! only the last [`OUTPUT_TAIL_LIMIT`] bytes of each. The low-speed marker is
//! detected while draining, because a flood of later messages can push it out
//! of the kept tail; an abort that hit it keeps its `FetchError::Timeout`
//! class instead of an ordinary failure.

use super::tree::TreeError;
use crate::process;
use crate::progress::CancellationToken;
use std::io;
use std::process::{Command, ExitStatus};
use std::time::Duration;

/// The most bytes Modn keeps from the end of each piped Git stream.
pub(crate) use crate::process::OUTPUT_TAIL_LIMIT;

/// Marker text that classifies a Git low-speed abort, matched in lowercase.
const LOW_SPEED_MARKERS: [&[u8]; 2] = [b"operation too slow", b"bytes/sec transferred"];

/// Hard deadline for one Git fetch or catalog clone.
///
/// Fifteen minutes covers a large fetch over a slow but working link. A
/// transfer that keeps making progress still ends at this point, because a
/// helper that keeps staging bytes must not run without a bound. The runner
/// receives the value as a parameter, so tests inject a short deadline.
pub(crate) const FETCH_DEADLINE: Duration = Duration::from_secs(15 * 60);

/// Why the Git runner returned no finished child.
#[derive(Debug)]
pub(crate) enum RunError {
    /// The operation token was cancelled before the child finished.
    Cancelled,
    /// The child ran past the hard deadline and was stopped.
    Timeout,
    /// The process tree could not be confined or confirmed stopped.
    Tree(TreeError),
    /// The operating system could not spawn, poll or reap the child.
    Io(io::Error),
}

/// One finished Git child and the bounded version of what it printed.
pub(crate) struct GitOutput {
    pub(crate) status: ExitStatus,
    /// Kept standard output tail. Git progress goes to its error stream, so
    /// no error message reads this field yet.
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

    /// The kept error text for an error message.
    ///
    /// A truncated stream says so before the kept tail, so the message stays
    /// near the limit even when Git printed far more.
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

/// Run the Git command under the shared bounded process runner.
///
/// A child that exits on its own still has its tree stopped and confirmed,
/// because a helper can outlive Git and keep writing.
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

/// Map a shared runner error onto the Git error contract.
///
/// The Git contract carries no output on a failure, so the kept tails that
/// the shared runner reports are dropped here.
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

/// Decode kept bytes that may start inside a character, cut at the limit.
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
