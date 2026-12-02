use crate::acquisition::git::tree::{self, TreeError, TreeGuard};
use crate::progress::{interrupt_token, CancellationToken};
use std::io::{self, Read};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub(crate) const OUTPUT_TAIL_LIMIT: usize = 64 * 1024;

const READ_CHUNK: usize = 8 * 1024;

pub(crate) const CHILD_POLL_INTERVAL: Duration = Duration::from_millis(25);

pub(crate) struct ProcessOutput {
    pub(crate) status: ExitStatus,
    pub(crate) stdout: Vec<u8>,
    pub(crate) stderr: Vec<u8>,
    pub(crate) stdout_truncated: bool,
    pub(crate) stderr_truncated: bool,
    pub(crate) stderr_marker_found: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Streams {
    pub(crate) stdout: Vec<u8>,
    pub(crate) stderr: Vec<u8>,
    pub(crate) stdout_truncated: bool,
    pub(crate) stderr_truncated: bool,
    pub(crate) stderr_marker_found: bool,
}

#[derive(Debug)]
pub(crate) enum RunError {
    Spawn(io::Error),
    Cancelled(Streams),
    Timeout(Streams),
    Io { error: io::Error, streams: Streams },
    Tree(TreeError),
}

pub(crate) fn run(
    command: &mut Command,
    token: &CancellationToken,
    deadline: Duration,
) -> Result<ProcessOutput, RunError> {
    run_with_markers(command, token, deadline, &[])
}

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

fn cancelled(token: &CancellationToken) -> bool {
    token.is_cancelled() || interrupt_token().is_cancelled()
}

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

#[derive(Debug)]
enum WaitFailure {
    Stopped(StopReason),
    Tree(TreeError),
}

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

fn stop(guard: &mut TreeGuard, child: &mut Child, reason: StopReason) -> WaitFailure {
    match guard.stop(child) {
        Ok(()) => WaitFailure::Stopped(reason),
        Err(error) => WaitFailure::Tree(error),
    }
}

fn stop_unattached(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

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

#[cfg(not(all(test, unix)))]
fn spawn(command: &mut Command) -> io::Result<Child> {
    command.spawn()
}

struct Drained {
    tail: Tail,
    marker_found: bool,
}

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

fn longest(markers: &[&[u8]]) -> usize {
    markers.iter().map(|marker| marker.len()).max().unwrap_or(1)
}

fn contains(text: &[u8], marker: &[u8]) -> bool {
    text.windows(marker.len()).any(|window| window == marker)
}

#[cfg(test)]
mod tests;
