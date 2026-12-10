use serde_json::Value;
use std::io;
use std::process::ExitStatus;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UncoveredApproval {
    pub(crate) native_injector: bool,
    pub(crate) executables: Vec<String>,
    pub(crate) complete: bool,
}

impl UncoveredApproval {
    fn from_envelope(value: &Value) -> Option<Self> {
        let uncovered = value.get("uncovered")?.as_object()?;
        let executables = uncovered.get("executables");
        Some(Self {
            native_injector: uncovered
                .get("native_injector")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            executables: executables
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
            complete: executables.is_some(),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ErrorEnvelope {
    pub(super) code: String,
    pub(super) approval: Option<UncoveredApproval>,
    pub(super) diagnostics: Vec<Value>,
}

fn is_code(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= 64
        && code
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
}

impl ErrorEnvelope {
    pub(super) fn parse(value: &Value) -> Option<Self> {
        let code = value.get("error")?.as_str()?;
        if !is_code(code) {
            return None;
        }
        let code = code.to_owned();
        let diagnostics = if code == "THEME_INVALID" {
            value
                .get("diagnostics")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        Some(Self {
            code,
            approval: UncoveredApproval::from_envelope(value),
            diagnostics,
        })
    }
}

#[derive(Debug)]
pub(crate) struct BackendError {
    kind: BackendErrorKind,
    code: Option<String>,
    approval: Option<Box<UncoveredApproval>>,
    diagnostics: Vec<Value>,
    message: String,
    log_details: Option<Box<str>>,
}

impl BackendError {
    pub(super) fn cancelled() -> Self {
        Self {
            kind: BackendErrorKind::Cancelled,
            code: Some("CANCELLED".into()),
            approval: None,
            diagnostics: Vec::new(),
            message: "Backend cancelled before the commit point; nothing changed".into(),
            log_details: None,
        }
    }

    pub(super) fn timeout(timeout: Duration) -> Self {
        Self {
            kind: BackendErrorKind::Timeout,
            code: None,
            approval: None,
            diagnostics: Vec::new(),
            message: format!(
                "Backend made no progress for {:.1} seconds before its commit point; the operation was cancelled and stopped",
                timeout.as_secs_f64()
            ),
            log_details: None,
        }
    }

    pub(super) fn fixed_timeout(timeout: Duration) -> Self {
        Self {
            kind: BackendErrorKind::Timeout,
            code: None,
            approval: None,
            diagnostics: Vec::new(),
            message: format!(
                "Backend exceeded {} seconds. A write may need recovery. Run CLI doctor and recover before retrying",
                timeout.as_secs()
            ),
            log_details: None,
        }
    }

    pub(super) fn refused(
        exit: ExitStatus,
        code: Option<String>,
        approval: Option<UncoveredApproval>,
        diagnostics: Vec<Value>,
        stderr: &[u8],
    ) -> Self {
        let message = match &code {
            Some(code) => format!("Backend refused ({exit}): {code}"),
            None => format!("Backend refused ({exit})"),
        };
        let log_details = code
            .is_none()
            .then(|| {
                let detail = String::from_utf8_lossy(stderr);
                let detail = detail.trim();
                (!detail.is_empty()).then(|| format!("{message}: {detail}").into_boxed_str())
            })
            .flatten();
        Self {
            kind: BackendErrorKind::Refused,
            code,
            approval: approval.map(Box::new),
            diagnostics,
            message,
            log_details,
        }
    }

    pub(super) fn output() -> Self {
        Self {
            kind: BackendErrorKind::Output,
            code: None,
            approval: None,
            diagnostics: Vec::new(),
            message: "Backend output exceeded its bound or could not be read".into(),
            log_details: None,
        }
    }

    pub(super) fn output_after_commit() -> Self {
        Self {
            kind: BackendErrorKind::Committed,
            code: Some("BACKEND_OUTPUT_TRUNCATED_AFTER_COMMIT".into()),
            approval: None,
            diagnostics: Vec::new(),
            message: "Backend committed the operation but its output could not be read or exceeded the output bound; refresh to see the result".into(),
            log_details: None,
        }
    }

    pub(super) fn spawn(error: io::Error) -> Self {
        Self {
            kind: BackendErrorKind::Spawn,
            code: None,
            approval: None,
            diagnostics: Vec::new(),
            message: format!("Cannot start configured backend: {error}"),
            log_details: None,
        }
    }

    pub(super) fn io(message: &str) -> Self {
        Self {
            kind: BackendErrorKind::Output,
            code: None,
            approval: None,
            diagnostics: Vec::new(),
            message: message.into(),
            log_details: None,
        }
    }

    pub(super) fn invalid_json() -> Self {
        Self {
            kind: BackendErrorKind::InvalidJson,
            code: None,
            approval: None,
            diagnostics: Vec::new(),
            message: "Backend returned invalid JSON; verify the configured CLI version".into(),
            log_details: None,
        }
    }

    #[must_use]
    pub(crate) fn kind(&self) -> BackendErrorKind {
        self.kind
    }

    #[must_use]
    pub(crate) fn code(&self) -> Option<&str> {
        self.code.as_deref()
    }

    #[must_use]
    pub(crate) fn approval(&self) -> Option<&UncoveredApproval> {
        self.approval.as_deref()
    }

    #[must_use]
    pub(crate) fn diagnostics(&self) -> &[Value] {
        &self.diagnostics
    }

    #[must_use]
    pub(super) fn log_details(&self) -> &str {
        self.log_details.as_deref().unwrap_or(&self.message)
    }
}

#[cfg(test)]
impl BackendError {
    pub(crate) fn refused_for_test(code: &str, approval: Option<UncoveredApproval>) -> Self {
        Self {
            kind: BackendErrorKind::Refused,
            code: Some(code.into()),
            approval: approval.map(Box::new),
            diagnostics: Vec::new(),
            message: String::new(),
            log_details: None,
        }
    }

    pub(crate) fn refused_from_envelope_for_test(text: &str) -> Self {
        let value: Value = serde_json::from_str(text).expect("a JSON envelope");
        let envelope = ErrorEnvelope::parse(&value).expect("a CLI error envelope");
        Self {
            kind: BackendErrorKind::Refused,
            code: Some(envelope.code),
            approval: envelope.approval.map(Box::new),
            diagnostics: envelope.diagnostics,
            message: String::new(),
            log_details: None,
        }
    }

    pub(crate) fn timeout_for_test() -> Self {
        Self::fixed_timeout(Duration::from_secs(60))
    }

    pub(crate) fn output_for_test() -> Self {
        Self::output()
    }
}

impl std::fmt::Display for BackendError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for BackendError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BackendErrorKind {
    Cancelled,
    Timeout,
    Refused,
    Output,
    Committed,
    Spawn,
    InvalidJson,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_envelope_keeps_the_native_flag_and_exact_executables() {
        let value = json!({
            "error": "NATIVE_INJECTOR_NOT_ALLOWED",
            "package": "main/fixture/mod",
            "uncovered": {
                "native_injector": true,
                "executables": ["tools/native-helper.exe", "engine/tools/inject.exe"]
            },
            "flags": ["--allow-native-injector", "--allow-executable"]
        });
        let envelope = ErrorEnvelope::parse(&value).expect("a CLI error envelope");
        assert_eq!(envelope.code, "NATIVE_INJECTOR_NOT_ALLOWED");
        let approval = envelope.approval.expect("uncovered capabilities");
        assert!(approval.native_injector);
        assert_eq!(
            approval.executables,
            ["tools/native-helper.exe", "engine/tools/inject.exe"]
        );
        assert!(approval.complete);
    }

    #[test]
    fn an_envelope_without_executables_is_incomplete() {
        let value = json!({
            "error": "NATIVE_INJECTOR_NOT_ALLOWED",
            "uncovered": {"native_injector": true}
        });
        let approval = ErrorEnvelope::parse(&value)
            .and_then(|envelope| envelope.approval)
            .expect("uncovered capabilities");
        assert!(approval.native_injector);
        assert!(approval.executables.is_empty());
        assert!(
            !approval.complete,
            "an empty list without the key must not assert that no executable is uncovered"
        );
    }

    #[test]
    fn a_theme_refusal_keeps_its_diagnostics() {
        let value = json!({
            "error": "THEME_INVALID",
            "message": "the theme is not valid",
            "diagnostics": [{
                "theme": "cyberpunk-2077/night-city",
                "path": "theme.css",
                "line": 12,
                "rule": "unknown-property",
                "message": "property \"transform\" is not allowed"
            }]
        });
        let envelope = ErrorEnvelope::parse(&value).expect("a CLI error envelope");
        assert_eq!(envelope.code, "THEME_INVALID");
        assert_eq!(envelope.diagnostics.len(), 1);
        assert_eq!(envelope.diagnostics[0]["rule"], "unknown-property");
    }

    #[test]
    fn a_plan_stale_envelope_keeps_its_code() {
        let value = json!({
            "error": "PLAN_STALE",
            "message": "the plan changed since it was made"
        });
        let envelope = ErrorEnvelope::parse(&value).expect("a CLI error envelope");
        assert_eq!(envelope.code, "PLAN_STALE");
    }

    #[test]
    fn a_diagnostics_key_is_ignored_for_other_codes() {
        let value = json!({
            "error": "PLAN_BLOCKED",
            "message": "the plan is blocked",
            "diagnostics": [{"rule": "css-syntax", "message": "unexpected token"}]
        });
        let envelope = ErrorEnvelope::parse(&value).expect("a CLI error envelope");
        assert_eq!(envelope.code, "PLAN_BLOCKED");
        assert!(envelope.diagnostics.is_empty());
    }

    #[test]
    fn malformed_error_codes_are_ignored() {
        for bad in ["", "lowercase", "WITH SPACE", &"A".repeat(65)] {
            let value = json!({"error": bad});
            assert!(ErrorEnvelope::parse(&value).is_none(), "bad code: {bad}");
        }
    }

    #[test]
    fn non_envelope_refusal_keeps_stderr_for_log_without_exposing_it_in_display() {
        #[cfg(windows)]
        let status = std::process::Command::new("cmd")
            .args(["/C", "exit 41"])
            .status()
            .expect("exit status");
        #[cfg(not(windows))]
        let status = std::process::Command::new("sh")
            .args(["-c", "exit 41"])
            .status()
            .expect("exit status");

        let plain = BackendError::refused(status, None, None, Vec::new(), b"  fixture refusal\n");
        assert!(!plain.to_string().contains("fixture refusal"));
        assert!(plain.log_details().starts_with("Backend refused"));
        assert!(plain.log_details().contains("fixture refusal"));

        let envelope = BackendError::refused(
            status,
            Some("PLAN_BLOCKED".into()),
            None,
            Vec::new(),
            b"fixture secret text",
        );
        assert_eq!(envelope.log_details(), envelope.to_string());
        assert!(!envelope.log_details().contains("fixture secret text"));
    }
}
