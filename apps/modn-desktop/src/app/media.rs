//! Catalog media for the webview: the `modn-media` protocol.
//!
//! The CLI downloads and verifies media into the cache (`modn media`). The
//! desktop serves only the files that the CLI returned, and it checks the size,
//! the BLAKE3 pin and the image signature again before it serves each one. The
//! webview never fetches a media URL.

use super::error::CommandError;
use super::state::AppState;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::Manager;

/// The origin the webview reads media from.
pub(crate) const MEDIA_BASE: &str = "http://modn-media.localhost/";
const MEDIA_LIMIT: u64 = 8 * 1024 * 1024;

/// The verified cache files the protocol may serve, by BLAKE3 pin.
#[derive(Default)]
pub(crate) struct MediaFiles {
    files: Mutex<HashMap<String, PathBuf>>,
}

fn valid_pin(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn sniff(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else {
        None
    }
}

impl MediaFiles {
    /// Records the files of a `modn media --json` answer and returns the
    /// webview list: one `{index, src, type}` per file.
    pub(crate) fn accept(&self, answer: &Value) -> Result<Value, CommandError> {
        let entries = answer
            .get("media")
            .and_then(Value::as_array)
            .ok_or_else(CommandError::backend_failed)?;
        let mut accepted = Vec::new();
        let mut files = Vec::new();
        for entry in entries {
            let pin = entry.get("blake3").and_then(Value::as_str);
            let path = entry.get("path").and_then(Value::as_str).map(PathBuf::from);
            let (Some(pin), Some(path)) = (pin, path) else {
                return Err(CommandError::backend_failed());
            };
            if !valid_pin(pin) || !path.is_absolute() {
                return Err(CommandError::backend_failed());
            }
            accepted.push(json!({
                "index": entry.get("index").cloned().unwrap_or(Value::Null),
                "src": format!("{MEDIA_BASE}{pin}"),
                "type": entry.get("type").cloned().unwrap_or(Value::Null),
            }));
            files.push((pin.to_string(), path));
        }
        let mut known = self
            .files
            .lock()
            .map_err(|_| CommandError::backend_failed())?;
        known.extend(files);
        Ok(Value::Array(accepted))
    }

    fn path(&self, pin: &str) -> Option<PathBuf> {
        self.files.lock().ok()?.get(pin).cloned()
    }

    /// The answer to one protocol request.
    pub(crate) fn load(&self, method: &str, request_path: &str) -> MediaResponse {
        if method != "GET" {
            return MediaResponse::status(405);
        }
        let pin = request_path.trim_start_matches('/');
        if !valid_pin(pin) {
            return MediaResponse::status(404);
        }
        self.path(pin)
            .and_then(|path| verified(&path, pin))
            .unwrap_or_else(|| MediaResponse::status(404))
    }
}

fn verified(path: &Path, pin: &str) -> Option<MediaResponse> {
    let file = fs::File::open(path).ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() {
        return None;
    }
    let mut body = Vec::new();
    file.take(MEDIA_LIMIT + 1).read_to_end(&mut body).ok()?;
    if body.is_empty() || body.len() as u64 > MEDIA_LIMIT {
        return None;
    }
    if blake3::hash(&body).to_hex().as_str() != pin {
        return None;
    }
    let content_type = sniff(&body)?;
    Some(MediaResponse {
        status: 200,
        content_type: Some(content_type),
        body,
    })
}

/// One protocol answer.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct MediaResponse {
    pub status: u16,
    pub content_type: Option<&'static str>,
    pub body: Vec<u8>,
}

impl MediaResponse {
    fn status(status: u16) -> Self {
        Self {
            status,
            content_type: None,
            body: Vec::new(),
        }
    }

    fn into_http(self) -> tauri::http::Response<Vec<u8>> {
        let mut builder = tauri::http::Response::builder()
            .status(self.status)
            .header("Cache-Control", "no-store")
            .header("X-Content-Type-Options", "nosniff");
        if let Some(content_type) = self.content_type {
            builder = builder.header("Content-Type", content_type);
        }
        builder
            .body(self.body)
            .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
    }
}

pub(super) fn register<R: tauri::Runtime>(builder: tauri::Builder<R>) -> tauri::Builder<R> {
    builder.register_uri_scheme_protocol("modn-media", |context, request| {
        let state = context.app_handle().state::<AppState>();
        state
            .media
            .load(request.method().as_str(), request.uri().path())
            .into_http()
    })
}

#[cfg(test)]
#[path = "media_tests.rs"]
mod tests;
