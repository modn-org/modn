#[cfg(test)]
use modn_cli_protocol::ErrorEnvelope;
use serde_json::Value;
use std::io;
use std::process::ExitStatus;
use std::time::Duration;

pub(crate) use modn_cli_protocol::UncoveredApproval;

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
