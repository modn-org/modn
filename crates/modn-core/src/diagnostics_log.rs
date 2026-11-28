//! The diagnostics log file, `log.txt`, in the manager profile.
//!
//! Each failed operation appends one JSON line with the time, the stable
//! error code, the operation and the full error details. Secret values are
//! redacted before the line is written. The file is limited to
//! [`LIMIT_BYTES`] and keeps [`ROTATIONS`] older files: `log.1.txt` is the
//! newest rotated file.

use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The log file name inside the manager profile.
pub const LOG_FILE: &str = "log.txt";
/// The size at which the log rotates.
pub const LIMIT_BYTES: u64 = 1024 * 1024;
/// The number of rotated files the log keeps.
pub const ROTATIONS: usize = 3;
/// The longest details text one entry keeps.
const DETAILS_LIMIT: usize = 16 * 1024;
/// Names whose values are never written.
const SECRET_NAMES: [&str; 7] = [
    "key",
    "apikey",
    "api_key",
    "token",
    "password",
    "secret",
    "authorization",
];

/// One failed operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct LogEntry {
    /// UTC time in RFC 3339 form.
    pub time: String,
    /// The program that wrote the entry, such as `cli` or `desktop`.
    pub source: String,
    /// The stable error code.
    pub code: String,
    /// The operation, such as `install`.
    pub operation: String,
    /// The full error details, with secrets redacted.
    pub details: String,
}

impl LogEntry {
    /// An entry stamped now, with redacted and bounded details.
    #[must_use]
    pub fn now(source: &str, code: &str, operation: &str, details: &str) -> Self {
        let mut details = redact(details);
        if details.len() > DETAILS_LIMIT {
            let mut end = DETAILS_LIMIT;
            while !details.is_char_boundary(end) {
                end -= 1;
            }
            details.truncate(end);
            details.push_str(" [truncated]");
        }
        Self {
            time: utc_now(),
            source: source.to_owned(),
            code: code.to_owned(),
            operation: operation.to_owned(),
            details,
        }
    }
}

/// The log path inside `profile`.
#[must_use]
pub fn path(profile: &Path) -> PathBuf {
    profile.join(LOG_FILE)
}

fn rotated(profile: &Path, index: usize) -> PathBuf {
    profile.join(format!("log.{index}.txt"))
}

/// Append `entry` to the log in `profile`, rotating first when it is full.
///
/// A profile that does not exist yet gets no log: a failed command must not
/// create manager state. A linked profile or log file gets no log either.
///
/// # Errors
///
/// Returns an error when the log cannot be written.
pub fn append(profile: &Path, entry: &LogEntry) -> io::Result<()> {
    if !writable(profile) {
        return Ok(());
    }
    let current = path(profile);
    let mut line = serde_json::to_vec(entry).map_err(io::Error::other)?;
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

/// Replace the value after each secret name followed by `=` or `:`.
#[must_use]
pub fn redact(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    let mut index = 0;
    while index < bytes.len() {
        let Some((name_end, value_start)) = secret_at(&lower, index) else {
            index += 1;
            continue;
        };
        let value_end = bytes[value_start..]
            .iter()
            .position(|byte| byte.is_ascii_whitespace() || b"&\"',;)]}".contains(byte))
            .map_or(bytes.len(), |offset| value_start + offset);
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

fn secret_at(lower: &str, index: usize) -> Option<(usize, usize)> {
    let bytes = lower.as_bytes();
    if index > 0 && (bytes[index - 1].is_ascii_alphanumeric() || bytes[index - 1] == b'_') {
        return None;
    }
    let rest = &bytes[index..];
    let name = SECRET_NAMES
        .iter()
        .find(|name| rest.starts_with(name.as_bytes()))?;
    let name_end = index + name.len();
    let mut cursor = name_end;
    while bytes.get(cursor) == Some(&b' ') {
        cursor += 1;
    }
    if !matches!(bytes.get(cursor), Some(b'=' | b':')) {
        return None;
    }
    cursor += 1;
    while bytes.get(cursor) == Some(&b' ') {
        cursor += 1;
    }
    Some((name_end, cursor))
}

fn utc_now() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    format_utc(seconds)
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
#[path = "diagnostics_log_tests.rs"]
mod tests;
