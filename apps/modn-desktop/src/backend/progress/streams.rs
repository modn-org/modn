use super::super::OUTPUT_LIMIT;
use modn_cli_protocol::{
    DecodedLine, ErrorEnvelope, LineSplitter, ProgressEvent, SplitLine, decode_line,
};
use std::io::{BufReader, Read};
use std::process::{ChildStderr, ChildStdout};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::time::Instant;

pub(super) enum StderrItem {
    Event(ProgressEvent),
    Envelope(ErrorEnvelope),
    Oversized,
    Done { raw: Vec<u8>, failed: bool },
}

pub(super) enum StdoutItem {
    Chunk(Vec<u8>),
    Oversized,
    Done { failed: bool },
}

const CHUNK: usize = 8 * 1024;

pub(super) fn read_stderr(
    stderr: ChildStderr,
    tx: Sender<StderrItem>,
    activity: Arc<AtomicU64>,
    start: Instant,
    capture_raw_limit: usize,
) {
    let mut reader = BufReader::new(stderr);
    let mut splitter = LineSplitter::new(OUTPUT_LIMIT as usize);
    let mut raw = Vec::new();
    let mut chunk = [0_u8; CHUNK];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => {
                if let Some(line) = splitter.finish() {
                    emit_line(&line, &tx);
                }
                let _ = tx.send(StderrItem::Done { raw, failed: false });
                return;
            }
            Ok(count) => {
                touch(&activity, start);
                if raw.len() < capture_raw_limit {
                    let remaining = capture_raw_limit - raw.len();
                    raw.extend_from_slice(&chunk[..count.min(remaining)]);
                }
                for split in splitter.feed(&chunk[..count]) {
                    match split {
                        SplitLine::Line(line) => emit_line(&line, &tx),
                        SplitLine::Oversized => {
                            let _ = tx.send(StderrItem::Oversized);
                        }
                    }
                }
            }
            Err(_) => {
                let _ = tx.send(StderrItem::Done { raw, failed: true });
                return;
            }
        }
    }
}

pub(super) fn read_stdout(
    stdout: ChildStdout,
    tx: Sender<StdoutItem>,
    activity: Arc<AtomicU64>,
    start: Instant,
) {
    let mut reader = stdout;
    let mut chunk = [0_u8; CHUNK];
    let mut total = 0_u64;
    let mut oversized = false;
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(count) => {
                touch(&activity, start);
                if oversized {
                    continue;
                }
                total += count as u64;
                if total > OUTPUT_LIMIT {
                    // Keep the pipe moving so a writer that committed is not
                    // blocked, and free the unusable result as it arrives.
                    oversized = true;
                    let _ = tx.send(StdoutItem::Oversized);
                } else if tx.send(StdoutItem::Chunk(chunk[..count].to_vec())).is_err() {
                    return;
                }
            }
            Err(_) => {
                let _ = tx.send(StdoutItem::Done { failed: true });
                return;
            }
        }
    }
    let _ = tx.send(StdoutItem::Done { failed: false });
}

fn touch(activity: &AtomicU64, start: Instant) {
    activity.store(start.elapsed().as_millis() as u64, Ordering::Relaxed);
}

fn emit_line(line: &[u8], tx: &Sender<StderrItem>) {
    match decode_line(line) {
        Some(DecodedLine::Progress(event)) => {
            let _ = tx.send(StderrItem::Event(event));
        }
        Some(DecodedLine::Error(envelope)) => {
            let _ = tx.send(StderrItem::Envelope(envelope));
        }
        None => {}
    }
}
