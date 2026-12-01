//! Real child processes for the bounded runner.
//!
//! Each stub is this test binary, re-run with [`STUB_ROLE`] as the filter that
//! selects [`stub_entry`]. A parent stub can start a grandchild, so a stop test
//! checks that the whole tree is gone and not just the direct child. The pids
//! are written to one file, so the test can check every member after the
//! runner returns. This is the same stub pattern as the Git tree tests, with no
//! external program and identical behavior on Windows and Unix.
#![cfg_attr(
    windows,
    expect(
        unsafe_code,
        reason = "the Windows pid check calls OpenProcess, GetExitCodeProcess and CloseHandle"
    )
)]

use super::*;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The environment variable that names the role of a re-run stub process.
const STUB_ROLE: &str = "MODN_TEST_PROCESS_STUB";
/// The environment variable that names the pid file shared by a stub tree.
const STUB_PIDS: &str = "MODN_TEST_PROCESS_PIDS";
/// The test filter that turns a re-run of this binary into a stub.
const STUB_TEST: &str = "process::tests::stub_entry";

/// A deadline that is long enough for the stub tree to form on a slow CI
/// machine, and short enough that the test is quick.
const STUB_DEADLINE: Duration = Duration::from_secs(10);

/// A deadline that only guards against a broken test that never finishes.
const NO_DEADLINE: Duration = Duration::from_secs(120);

/// The bounded wait for a stub tree to report its pids.
const PID_WAIT: Duration = Duration::from_secs(30);

/// The stub entry point. A normal test run has no role and returns at once;
/// a re-run with [`STUB_ROLE`] becomes the requested child.
#[test]
fn stub_entry() {
    let Ok(role) = std::env::var(STUB_ROLE) else {
        return;
    };
    let pids = PathBuf::from(std::env::var_os(STUB_PIDS).expect("stub pid file"));
    act_as_stub(&role, &pids);
}

/// Run the role of one stub process. Only `exit` returns out of this.
fn act_as_stub(role: &str, pids: &Path) -> ! {
    match role {
        "exit-zero" => {
            let mut stdout = std::io::stdout().lock();
            stdout.write_all(b"stub stdout\n").expect("stub stdout");
            stdout.flush().expect("stub stdout flush");
            let mut stderr = std::io::stderr().lock();
            stderr.write_all(b"stub stderr\n").expect("stub stderr");
            std::process::exit(0);
        }
        "exit-three" => {
            let mut stderr = std::io::stderr().lock();
            stderr.write_all(b"stub failed\n").expect("stub stderr");
            std::process::exit(3);
        }
        "flood" => {
            let mut stdout = std::io::stdout().lock();
            let mut stderr = std::io::stderr().lock();
            for _ in 0..4 * OUTPUT_TAIL_LIMIT / READ_CHUNK {
                stdout.write_all(&[b'o'; READ_CHUNK]).expect("stub stdout");
                stderr.write_all(&[b'e'; READ_CHUNK]).expect("stub stderr");
            }
            stdout.flush().expect("stub stdout flush");
            std::process::exit(0);
        }
        "tree" => {
            record_pid(pids);
            let mut stderr = std::io::stderr().lock();
            stderr.write_all(b"stub waiting\n").expect("stub stderr");
            spawn_stub("leaf", pids);
            block_forever();
        }
        "leaf" => {
            record_pid(pids);
            block_forever();
        }
        other => {
            eprintln!("unknown stub role {other}");
            std::process::exit(2);
        }
    }
}

fn block_forever() -> ! {
    loop {
        std::thread::sleep(Duration::from_secs(30));
    }
}

fn record_pid(pids: &Path) {
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(pids)
        .expect("stub pid file");
    writeln!(file, "{}", std::process::id()).expect("stub pid write");
}

#[expect(
    clippy::zombie_processes,
    reason = "the stub child blocks until the runner stops the whole tree; this process never reaps it"
)]
fn spawn_stub(role: &str, pids: &Path) {
    Command::new(std::env::current_exe().expect("the test binary path"))
        .arg(STUB_TEST)
        .env(STUB_ROLE, role)
        .env(STUB_PIDS, pids)
        .spawn()
        .expect("stub process");
}

/// A command that re-runs this test binary in the requested stub role.
fn stub_command(role: &str, pids: &Path) -> Command {
    let mut command = Command::new(std::env::current_exe().expect("the test binary path"));
    command
        .arg(STUB_TEST)
        .env(STUB_ROLE, role)
        .env(STUB_PIDS, pids);
    command
}

/// Read the pids that the stub tree reported, and fail clearly when it did not
/// report at least `minimum` members.
fn stub_pids(pids: &Path, minimum: usize) -> Vec<u32> {
    let contents = fs::read_to_string(pids).unwrap_or_default();
    let pids: Vec<u32> = contents
        .lines()
        .filter_map(|line| line.trim().parse().ok())
        .collect();
    assert!(
        pids.len() >= minimum,
        "the stub tree reported {} of its {minimum} expected processes within {PID_WAIT:?}: {contents:?}",
        pids.len()
    );
    pids
}

/// Poll until the stub tree reported both descendants, or the bounded wait
/// elapses.
fn wait_for_pids(pids: &Path) -> bool {
    let deadline = Instant::now() + PID_WAIT;
    loop {
        let reported = fs::read_to_string(pids).map(|contents| {
            contents
                .lines()
                .filter(|line| !line.trim().is_empty())
                .count()
        });
        if reported.is_ok_and(|count| count >= 2) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Check that every pid of the stub tree is gone.
fn assert_tree_dead(pids: &Path, minimum: usize) {
    for pid in stub_pids(pids, minimum) {
        assert!(
            !process_alive(pid),
            "stub process {pid} is still alive after the runner returned"
        );
    }
}

#[cfg(windows)]
fn process_alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    // SAFETY: The call takes plain values and returns a handle that this
    // function closes once.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return false;
    }
    let mut code = 0_u32;
    // SAFETY: `process` is a live process handle and `code` is writable.
    let queried = unsafe { GetExitCodeProcess(process, &mut code) };
    // SAFETY: The handle is live and is closed once here.
    unsafe {
        CloseHandle(process);
    }
    queried != 0 && code == STILL_ACTIVE as u32
}

#[cfg(unix)]
fn process_alive(pid: u32) -> bool {
    use rustix::io::Errno;
    use rustix::process::{test_kill_process, Pid};

    match Pid::from_raw(pid as i32) {
        Some(pid) => match test_kill_process(pid) {
            Ok(()) => true,
            Err(Errno::SRCH) => false,
            Err(_) => true,
        },
        None => false,
    }
}

#[test]
fn the_tail_keeps_only_the_last_limit_bytes() {
    let mut tail = Tail::default();
    let mut last = Vec::new();
    for index in 0..20 * 1024 {
        last = vec![b'a'; 1024];
        last[0] = b'a' + (index % 26) as u8;
        tail.push(&last);
    }
    assert_eq!(tail.bytes.len(), OUTPUT_TAIL_LIMIT);
    assert!(tail.truncated);
    assert_eq!(
        tail.bytes[OUTPUT_TAIL_LIMIT - 1024..],
        last[..],
        "the kept bytes are the last bytes written"
    );
}

#[test]
fn one_oversized_chunk_keeps_its_last_limit_bytes() {
    let mut tail = Tail::default();
    let chunk = vec![b'z'; OUTPUT_TAIL_LIMIT * 3];
    tail.push(&chunk[..OUTPUT_TAIL_LIMIT * 2]);
    tail.push(&chunk);
    assert_eq!(tail.bytes.len(), OUTPUT_TAIL_LIMIT);
    assert_eq!(tail.bytes, chunk[chunk.len() - OUTPUT_TAIL_LIMIT..]);
    assert!(tail.truncated);
}

#[test]
fn short_output_is_kept_whole_and_not_marked_truncated() {
    let mut tail = Tail::default();
    tail.push(b"fatal: unable to access the remote\n");
    assert!(!tail.truncated);
    assert_eq!(tail.bytes, b"fatal: unable to access the remote\n");
}

#[test]
fn a_marker_split_across_two_reads_is_found() {
    let markers: &'static [&'static [u8]] = &[b"operation too slow", b"bytes/sec transferred"];
    let mut scan = MarkerScan::new(markers);
    scan.feed(b"error: RPC failed; curl 28 Operation too sl");
    assert!(!scan.seen, "the first read ends inside the marker");
    scan.feed(b"ow. Less than 1 bytes/sec transferred the last 90");
    assert!(scan.seen, "the marker continued across the read boundary");
}

#[test]
fn a_marker_is_found_in_any_case() {
    let markers: &'static [&'static [u8]] = &[b"operation too slow", b"bytes/sec transferred"];
    let mut scan = MarkerScan::new(markers);
    scan.feed(b"fatal: BYTES/SEC TRANSFERRED the last 90 seconds");
    assert!(scan.seen);
}

#[test]
fn a_marker_before_a_flood_is_remembered_outside_the_tail() {
    let markers: &'static [&'static [u8]] = &[b"operation too slow", b"bytes/sec transferred"];
    let mut scan = MarkerScan::new(markers);
    scan.feed(
        b"fatal: Operation too slow. Less than 1 bytes/sec transferred the last 90 seconds\n",
    );
    let flood = vec![b'x'; READ_CHUNK];
    for _ in 0..(20 * 1024 * 1024 / READ_CHUNK) {
        scan.feed(&flood);
    }
    assert!(scan.seen, "the classification survives the flood");
    assert!(!contains(&scan.carry, b"operation too slow"));
}

#[test]
fn a_normal_exit_captures_both_streams() {
    let root = tempfile::tempdir().expect("temp");
    let pids = root.path().join("pids");
    let mut command = stub_command("exit-zero", &pids);
    let output = run(&mut command, &CancellationToken::new(), NO_DEADLINE)
        .expect("the stub exits on its own");
    assert!(output.status.success());
    assert!(
        output.stdout.ends_with(b"stub stdout\n"),
        "the kept stdout tail ends with what the stub wrote: {:?}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert_eq!(output.stderr, b"stub stderr\n");
    assert!(!output.stdout_truncated);
    assert!(!output.stderr_truncated);
}

#[test]
fn a_non_zero_exit_is_an_ordinary_output() {
    let root = tempfile::tempdir().expect("temp");
    let pids = root.path().join("pids");
    let mut command = stub_command("exit-three", &pids);
    let output = run(&mut command, &CancellationToken::new(), NO_DEADLINE)
        .expect("a failed child is an ordinary output");
    assert_eq!(output.status.code(), Some(3));
    assert_eq!(output.stderr, b"stub failed\n");
}

#[test]
fn a_stream_that_exceeds_the_tail_limit_keeps_the_last_bytes() {
    let root = tempfile::tempdir().expect("temp");
    let pids = root.path().join("pids");
    let mut command = stub_command("flood", &pids);
    let output =
        run(&mut command, &CancellationToken::new(), NO_DEADLINE).expect("the flood child exits");
    assert!(output.status.success());
    assert_eq!(output.stdout.len(), OUTPUT_TAIL_LIMIT);
    assert_eq!(output.stderr.len(), OUTPUT_TAIL_LIMIT);
    assert!(output.stdout_truncated);
    assert!(output.stderr_truncated);
    assert!(output.stdout.iter().all(|byte| *byte == b'o'));
    assert!(output.stderr.iter().all(|byte| *byte == b'e'));
}

#[test]
fn a_hard_deadline_stops_the_whole_stub_tree() {
    let root = tempfile::tempdir().expect("temp");
    let pids = root.path().join("pids");
    let mut command = stub_command("tree", &pids);
    let error = run(&mut command, &CancellationToken::new(), STUB_DEADLINE)
        .err()
        .expect("a stub tree that never finishes must hit the hard deadline");
    match error {
        RunError::Timeout(streams) => {
            assert_eq!(streams.stderr, b"stub waiting\n", "the kept tail survives");
        }
        other => panic!("expected a timeout, got {other:?}"),
    }
    assert_tree_dead(&pids, 2);
}

#[test]
fn a_cancel_stops_the_whole_stub_tree() {
    let root = tempfile::tempdir().expect("temp");
    let pids = root.path().join("pids");
    let mut command = stub_command("tree", &pids);
    let token = CancellationToken::new();
    let watcher = std::thread::spawn({
        let pids = pids.clone();
        let token = token.clone();
        move || {
            let formed = wait_for_pids(&pids);
            token.cancel();
            formed
        }
    });

    let error = run(&mut command, &token, NO_DEADLINE)
        .err()
        .expect("a cancelled child must fail");
    let formed = watcher.join().expect("watcher thread");
    assert!(formed, "the stub tree did not form within {PID_WAIT:?}");
    match error {
        RunError::Cancelled(streams) => {
            assert_eq!(streams.stderr, b"stub waiting\n", "the kept tail survives");
        }
        other => panic!("expected a cancellation, got {other:?}"),
    }
    assert_tree_dead(&pids, 2);
}
