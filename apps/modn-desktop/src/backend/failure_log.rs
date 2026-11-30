//! The desktop's writer for the diagnostics log, `log.txt`, in the manager
//! profile.
//!
//! The desktop links no `modn-core`, so this mirrors the CLI's JSON-line
//! format, size limit, rotation and redaction. The CLI logs every failure it
//! reports with an error envelope; the desktop logs the failures the CLI
//! cannot report, such as a timeout, a crash or malformed output.

use serde::Serialize;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const LOG_FILE: &str = "log.txt";
const LIMIT_BYTES: u64 = 1024 * 1024;
const ROTATIONS: usize = 3;
const DETAILS_LIMIT: usize = 16 * 1024;
const SECRET_NAMES: [&str; 7] = [
    "key",
    "apikey",
    "api_key",
    "token",
    "password",
    "secret",
    "authorization",
];
/// Text every CLI error envelope holds; the CLI already logged that failure.
const ENVELOPE_MARKER: &str = "\"error\":";

#[derive(Debug, Serialize)]
struct Entry<'a> {
    time: String,
    source: &'static str,
    code: &'a str,
    operation: &'a str,
    details: String,
}

/// The log path inside `profile`.
pub(crate) fn path(profile: &Path) -> PathBuf {
    profile.join(LOG_FILE)
}

/// Whether the CLI already logged the failure that `details` describe.
pub(crate) fn logged_by_cli(details: &str) -> bool {
    details.contains(ENVELOPE_MARKER)
}

/// Append one desktop entry to an existing profile. A write failure is
/// ignored: the log must never hide the failure it records.
pub(crate) fn record(profile: &Path, code: &str, operation: &str, details: &str) {
    let _ = append(profile, code, operation, details);
}

fn append(profile: &Path, code: &str, operation: &str, details: &str) -> io::Result<()> {
    let entry = Entry {
        time: format_utc(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_secs()),
        ),
        source: "desktop",
        code,
        operation,
        details: bounded(&redact(details)),
    };
    if !writable(profile) {
        return Ok(());
    }
    let current = path(profile);
    let mut line = serde_json::to_vec(&entry).map_err(io::Error::other)?;
    line.push(b'\n');
    let size = fs::metadata(&current).map_or(0, |metadata| metadata.len());
    if size > 0 && size + line.len() as u64 > LIMIT_BYTES {
        rotate(profile)?;
    }
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(current)?
        .write_all(&line)
}

fn rotated(profile: &Path, index: usize) -> PathBuf {
    profile.join(format!("log.{index}.txt"))
}

/// Whether `path` is a real entry of the wanted kind, not a link or junction.
fn plain(path: &Path, directory: bool) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| {
        !metadata.file_type().is_symlink()
            && if directory {
                metadata.is_dir()
            } else {
                metadata.is_file()
            }
    })
}

/// Whether the log may be written: the profile is a real folder, and each log
/// file that exists is a real file. Modn never writes through a link.
fn writable(profile: &Path) -> bool {
    plain(profile, true)
        && std::iter::once(path(profile))
            .chain((1..=ROTATIONS).map(|index| rotated(profile, index)))
            .all(|file| fs::symlink_metadata(&file).is_err() || plain(&file, false))
}

fn rotate(profile: &Path) -> io::Result<()> {
    let oldest = rotated(profile, ROTATIONS);
    if oldest.exists() {
        fs::remove_file(oldest)?;
    }
    for index in (1..ROTATIONS).rev() {
        let from = rotated(profile, index);
        if from.exists() {
            fs::rename(from, rotated(profile, index + 1))?;
        }
    }
    fs::rename(path(profile), rotated(profile, 1))
}

fn bounded(details: &str) -> String {
    if details.len() <= DETAILS_LIMIT {
        return details.to_owned();
    }
    let mut end = DETAILS_LIMIT;
    while !details.is_char_boundary(end) {
        end -= 1;
    }
    format!("{} [truncated]", &details[..end])
}

/// Replace each secret value: the text after a secret name, its `=` or `:`,
/// an optional quote and an optional HTTP authentication scheme.
fn redact(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    let mut index = 0;
    while index < bytes.len() {
        let Some((name_end, value_start, quote)) = secret_at(lower.as_bytes(), index) else {
            index += 1;
            continue;
        };
        let value_end = secret_end(bytes, value_start, quote);
        if value_end > value_start {
            out.push_str(&text[copied..value_start]);
            out.push_str("[redacted]");
            copied = value_end;
            index = value_end;
        } else {
            index = name_end;
        }
    }
    out.push_str(&text[copied..]);
    out
}

fn secret_at(bytes: &[u8], index: usize) -> Option<(usize, usize, Option<u8>)> {
    if index > 0 && (bytes[index - 1].is_ascii_alphanumeric() || bytes[index - 1] == b'_') {
        return None;
    }
    let rest = &bytes[index..];
    let name = SECRET_NAMES
        .iter()
        .find(|name| rest.starts_with(name.as_bytes()))?;
    let name_end = index + name.len();
    let mut cursor = skip_blanks(bytes, name_end);
    // A JSON object quotes its key: `{"apikey": "..."}`.
    if matches!(bytes.get(cursor), Some(b'"' | b'\'')) {
        cursor = skip_blanks(bytes, cursor + 1);
    }
    if !matches!(bytes.get(cursor), Some(b'=' | b':')) {
        return None;
    }
    cursor = skip_blanks(bytes, cursor + 1);
    let quote = match bytes.get(cursor) {
        Some(&quote @ (b'"' | b'\'')) => {
            cursor += 1;
            Some(quote)
        }
        _ => None,
    };
    Some((name_end, cursor, quote))
}

fn skip_blanks(bytes: &[u8], mut cursor: usize) -> usize {
    while matches!(bytes.get(cursor), Some(b' ' | b'\t')) {
        cursor += 1;
    }
    cursor
}

fn secret_end(bytes: &[u8], start: usize, quote: Option<u8>) -> usize {
    if let Some(quote) = quote {
        return bytes[start..]
            .iter()
            .position(|&byte| byte == quote)
            .map_or(bytes.len(), |offset| start + offset);
    }
    let end = plain_end(bytes, start);
    if end == start {
        return end;
    }
    // `Authorization: Bearer <token>` keeps the credential in the next token.
    let scheme = &bytes[start..end];
    if scheme.eq_ignore_ascii_case(b"bearer") || scheme.eq_ignore_ascii_case(b"basic") {
        let credential = skip_blanks(bytes, end);
        if credential > end {
            let credential_end = plain_end(bytes, credential);
            if credential_end > credential {
                return credential_end;
            }
        }
    }
    end
}

fn plain_end(bytes: &[u8], start: usize) -> usize {
    bytes[start..]
        .iter()
        .position(|byte| byte.is_ascii_whitespace() || b"&\"',;)]}".contains(byte))
        .map_or(bytes.len(), |offset| start + offset)
}

fn format_utc(seconds: u64) -> String {
    let days = i64::try_from(seconds / 86_400).unwrap_or(0);
    let rest = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// Howard Hinnant's `civil_from_days` for the proleptic Gregorian calendar.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
#[path = "failure_log_tests.rs"]
mod tests;
