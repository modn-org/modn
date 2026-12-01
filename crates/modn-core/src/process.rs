//! Run one child process with bounded output and a confined process tree.
//!
//! A child can write to its piped streams without limit, so Modn drains both
//! continuously on their own threads and keeps only the last
//! [`OUTPUT_TAIL_LIMIT`] bytes of each. A caller can watch the error stream for
//! byte markers while it drains, because a flood of later output can push a
//! marker out of the kept tail.
//!
//! The wait loop observes the operation's cancellation token, the process-wide
//! interrupt token and the hard deadline, so a cancelled, interrupted or
//! overlong child stops at once. Every child starts inside its own process tree
//! confinement, reused from the Git acquisition runner: a Windows job object or
//! a Unix process group. A stop terminates the whole tree and confirms that it
//! is empty before this module returns.

use crate::acquisition::git::tree::{self, TreeError, TreeGuard};
use crate::progress::{interrupt_token, CancellationToken};
use std::io::{self, Read};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// The most bytes Modn keeps from the end of each piped stream.
pub(crate) const OUTPUT_TAIL_LIMIT: usize = 64 * 1024;

const READ_CHUNK: usize = 8 * 1024;

/// How long the wait loop sleeps before it checks the child and the tokens.
pub(crate) const CHILD_POLL_INTERVAL: Duration = Duration::from_millis(25);

/// The bounded output of a child that exited on its own.
pub(crate) struct ProcessOutput {
    /// The exit status the operating system reported.
    pub(crate) status: ExitStatus,
    /// Kept standard output tail.
    pub(crate) stdout: Vec<u8>,
    /// Kept standard error tail.
    pub(crate) stderr: Vec<u8>,
    /// Whether standard output lost bytes before the kept tail.
    pub(crate) stdout_truncated: bool,
    /// Whether standard error lost bytes before the kept tail.
    pub(crate) stderr_truncated: bool,
    /// Whether the error stream held one of the caller's markers at any point.
    pub(crate) stderr_marker_found: bool,
}

/// The bounded tails a child had written when the runner stopped it.
#[derive(Debug, Default)]
pub(crate) struct Streams {
    pub(crate) stdout: Vec<u8>,
    pub(crate) stderr: Vec<u8>,
    pub(crate) stdout_truncated: bool,
    pub(crate) stderr_truncated: bool,
    pub(crate) stderr_marker_found: bool,
}

/// Why the runner returned no finished child.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the kept tails are reported to the deploy caller next; the Git contract drops them today"
    )
)]
#[derive(Debug)]
pub(crate) enum RunError {
    /// The operating system could not spawn the child.
    Spawn(io::Error),
    /// The operation token or the process-wide interrupt asked to stop.
    Cancelled(Streams),
    /// The child ran past the hard deadline and was stopped.
    Timeout(Streams),
    /// The operating system could not wait for the child; it was stopped.
    Io {
        /// The wait error.
        error: io::Error,
        /// What the child printed before it was stopped.
        #[expect(
            dead_code,
            reason = "the runner keeps the tails for a caller that reports them; the Git contract drops them"
        )]
        streams: Streams,
    },
    /// The process tree could not be confined or confirmed stopped.
    Tree(TreeError),
}

/// Run `command` with a null stdin and piped output streams.
///
/// Both readers run on their own threads, so neither pipe fills while the
/// child runs. The caller's own stdio settings are replaced. The child starts
/// inside its own process tree. The wait loop checks `token` and
/// [`interrupt_token`] every [`CHILD_POLL_INTERVAL`] and stops the tree when
/// either is cancelled, or when the `deadline` passes. A child that exits on
/// its own still has its tree stopped and confirmed, because a helper can
/// outlive it and keep writing.
///
/// Both readers are joined before this returns, unless the tree cannot be
/// confirmed stopped; then the readers are detached so the error can return.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the deploy runner calls this next; the Git runner is the only caller today and needs markers"
    )
)]
pub(crate) fn run(
    command: &mut Command,
    token: &CancellationToken,
    deadline: Duration,
) -> Result<ProcessOutput, RunError> {
    run_with_markers(command, token, deadline, &[])
}

/// Run `command` and report whether its error stream held one of `markers`.
///
/// Markers are lowercase byte strings. Matching is ASCII case-insensitive and
/// spans read boundaries, and a marker that later scrolled out of the kept
/// tail is still found.
pub(crate) fn run_with_markers(
    command: &mut Command,
    token: &CancellationToken,
    deadline: Duration,
    markers: &'static [&'static [u8]],
) -> Result<ProcessOutput, RunError> {
    if cancelled(token) {
        return Err(RunError::Cancelled(Streams::default()));
    }
    tree::confine(command).map_err(RunError::Tree)?;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = spawn(command).map_err(RunError::Spawn)?;
    let mut guard = match TreeGuard::attach(&child) {
        Ok(guard) => guard,
        Err(error) => {
            stop_unattached(&mut child);
            return Err(RunError::Tree(error));
        }
    };
    let stdout = child
        .stdout
        .take()
        .expect("ProcessOutput invariant: stdout is piped");
    let stderr = child
        .stderr
        .take()
        .expect("ProcessOutput invariant: stderr is piped");
    let reader = thread::spawn(move || drain(stdout, &[]));
    let error_reader = thread::spawn(move || drain(stderr, markers));
    let status = match wait_for_child(&mut child, token, deadline, &mut guard) {
        Ok(status) => status,
        // A live descendant can hold the pipes open. Detaching the readers
        // lets the stable error return instead of blocking forever.
        Err(WaitFailure::Tree(error)) => return Err(RunError::Tree(error)),
        Err(WaitFailure::Stopped(reason)) => {
            // The tree is confirmed empty, so both readers see end-of-file.
            let streams = join(reader, error_reader);
            return Err(reason.into_error(streams));
        }
    };
    let streams = join(reader, error_reader);
    Ok(ProcessOutput {
        status,
        stdout: streams.stdout,
        stderr: streams.stderr,
        stdout_truncated: streams.stdout_truncated,
        stderr_truncated: streams.stderr_truncated,
        stderr_marker_found: streams.stderr_marker_found,
    })
}

/// Whether the operation or the process-wide interrupt asks to stop.
fn cancelled(token: &CancellationToken) -> bool {
    token.is_cancelled() || interrupt_token().is_cancelled()
}

/// Why the wait loop stopped a child that did not exit.
#[derive(Debug)]
enum StopReason {
    Cancelled,
    Timeout,
    Io(io::Error),
}

impl StopReason {
    fn into_error(self, streams: Streams) -> RunError {
        match self {
            Self::Cancelled => RunError::Cancelled(streams),
            Self::Timeout => RunError::Timeout(streams),
            Self::Io(error) => RunError::Io { error, streams },
        }
    }
}

/// Either a stopped child, or a tree that could not be confirmed empty.
#[derive(Debug)]
enum WaitFailure {
    Stopped(StopReason),
    Tree(TreeError),
}

/// Wait for the child, and stop its tree on a cancel, the deadline or a poll
/// error. A normal exit still stops and confirms the tree.
fn wait_for_child(
    child: &mut Child,
    token: &CancellationToken,
    deadline: Duration,
    guard: &mut TreeGuard,
) -> Result<ExitStatus, WaitFailure> {
    let started = Instant::now();
    loop {
        if cancelled(token) {
            return Err(stop(guard, child, StopReason::Cancelled));
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                guard.finish().map_err(WaitFailure::Tree)?;
                return Ok(status);
            }
            Ok(None) => {
                if started.elapsed() >= deadline {
                    return Err(stop(guard, child, StopReason::Timeout));
                }
                thread::sleep(CHILD_POLL_INTERVAL);
            }
            Err(error) => return Err(stop(guard, child, StopReason::Io(error))),
        }
    }
}

/// Stop the tree and keep `reason`, unless the stop itself fails.
fn stop(guard: &mut TreeGuard, child: &mut Child, reason: StopReason) -> WaitFailure {
    match guard.stop(child) {
        Ok(()) => WaitFailure::Stopped(reason),
        Err(error) => WaitFailure::Tree(error),
    }
}

/// Kill and reap a child whose tree was never adopted.
fn stop_unattached(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// Spawn the confined child.
///
/// A test build on Unix retries [`io::ErrorKind::ExecutableFileBusy`]: sibling
/// test threads write executable stubs while other threads fork, and a child
/// that inherits the stub's write descriptor keeps the file busy until it execs.
#[cfg(all(test, unix))]
fn spawn(command: &mut Command) -> io::Result<Child> {
    const RETRIES: u32 = 50;
    const RETRY_DELAY: Duration = Duration::from_millis(10);
    let mut attempt = 0;
    loop {
        match command.spawn() {
            Err(error)
                if error.kind() == io::ErrorKind::ExecutableFileBusy && attempt < RETRIES =>
            {
                attempt += 1;
                thread::sleep(RETRY_DELAY);
            }
            result => return result,
        }
    }
}

/// Spawn the confined child.
#[cfg(not(all(test, unix)))]
fn spawn(command: &mut Command) -> io::Result<Child> {
    command.spawn()
}

/// One drained stream: the kept tail and whether a marker was found.
struct Drained {
    tail: Tail,
    marker_found: bool,
}

/// Read one stream to its end, keeping the bounded tail and the markers.
fn drain(mut stream: impl Read, markers: &'static [&'static [u8]]) -> Drained {
    let mut tail = Tail::default();
    let mut scan = MarkerScan::new(markers);
    let mut buffer = [0u8; READ_CHUNK];
    loop {
        match stream.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                tail.push(&buffer[..read]);
                scan.feed(&buffer[..read]);
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    Drained {
        tail,
        marker_found: scan.seen,
    }
}

/// Join both reader threads into the bounded tails.
fn join(reader: thread::JoinHandle<Drained>, error_reader: thread::JoinHandle<Drained>) -> Streams {
    let reader = reader.join().expect("the stdout reader does not panic");
    let error_reader = error_reader
        .join()
        .expect("the stderr reader does not panic");
    Streams {
        stdout: reader.tail.bytes,
        stderr: error_reader.tail.bytes,
        stdout_truncated: reader.tail.truncated,
        stderr_truncated: error_reader.tail.truncated,
        stderr_marker_found: error_reader.marker_found,
    }
}

/// The last bytes of one stream, never more than [`OUTPUT_TAIL_LIMIT`].
#[derive(Default)]
struct Tail {
    bytes: Vec<u8>,
    truncated: bool,
}

impl Tail {
    fn push(&mut self, chunk: &[u8]) {
        if chunk.len() >= OUTPUT_TAIL_LIMIT {
            self.bytes.clear();
            self.bytes
                .extend_from_slice(&chunk[chunk.len() - OUTPUT_TAIL_LIMIT..]);
            self.truncated = true;
            return;
        }
        let total = self.bytes.len() + chunk.len();
        if total > OUTPUT_TAIL_LIMIT {
            self.bytes.drain(..total - OUTPUT_TAIL_LIMIT);
            self.truncated = true;
        }
        self.bytes.extend_from_slice(chunk);
    }
}

/// Find one of `markers` in a stream of chunks, across chunk boundaries.
struct MarkerScan {
    markers: &'static [&'static [u8]],
    carry: Vec<u8>,
    seen: bool,
}

impl MarkerScan {
    fn new(markers: &'static [&'static [u8]]) -> Self {
        Self {
            markers,
            carry: Vec::new(),
            seen: false,
        }
    }

    fn feed(&mut self, chunk: &[u8]) {
        if self.seen || self.markers.is_empty() {
            return;
        }
        let mut probe = std::mem::take(&mut self.carry);
        probe.extend_from_slice(chunk);
        let lowered = probe.to_ascii_lowercase();
        if self.markers.iter().any(|marker| contains(&lowered, marker)) {
            self.seen = true;
            return;
        }
        let keep = longest(self.markers).saturating_sub(1);
        let start = lowered.len().saturating_sub(keep);
        self.carry = lowered[start..].to_vec();
    }
}

/// The length of the longest marker.
fn longest(markers: &[&[u8]]) -> usize {
    markers.iter().map(|marker| marker.len()).max().unwrap_or(1)
}

fn contains(text: &[u8], marker: &[u8]) -> bool {
    text.windows(marker.len()).any(|window| window == marker)
}

#[cfg(test)]
mod tests;
