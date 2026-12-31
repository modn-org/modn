use super::theme_diagnostics::{ThemeDiagnostic, sanitize};
use crate::backend::error::UncoveredApproval;
use crate::backend::{BackendError, BackendErrorKind};
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct ApprovalRequest {
    #[serde(rename = "nativeInjector")]
    pub(crate) native_injector: bool,
    pub(crate) executables: Vec<String>,
    pub(crate) complete: bool,
}

impl ApprovalRequest {
    fn incomplete(native_injector: bool) -> Self {
        Self {
            native_injector,
            executables: Vec::new(),
            complete: false,
        }
    }
}

impl From<&UncoveredApproval> for ApprovalRequest {
    fn from(approval: &UncoveredApproval) -> Self {
        Self {
            native_injector: approval.native_injector,
            executables: approval.executables.clone(),
            complete: approval.complete,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CommandError {
    PlanBlocked,
    PlanStale,
    DigestMismatch,
    ApprovalRequired(ApprovalRequest),
    Code {
        code: String,
        approval: Option<ApprovalRequest>,
        diagnostics: Vec<ThemeDiagnostic>,
    },
}

#[derive(Serialize)]
struct WireCommandError<'a> {
    code: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    approval: Option<&'a ApprovalRequest>,
    #[serde(skip_serializing_if = "slice_is_empty")]
    diagnostics: &'a [ThemeDiagnostic],
}

fn slice_is_empty<T>(slice: &&[T]) -> bool {
    slice.is_empty()
}

impl Serialize for CommandError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        WireCommandError {
            code: self.code(),
            approval: self.approval(),
            diagnostics: self.diagnostics(),
        }
        .serialize(serializer)
    }
}

impl CommandError {
    pub(crate) fn new(code: &str) -> Self {
        Self::Code {
            code: code.to_string(),
            approval: None,
            diagnostics: Vec::new(),
        }
    }

    pub(crate) fn code(&self) -> &str {
        match self {
            Self::PlanBlocked => "PLAN_BLOCKED",
            Self::PlanStale => "PLAN_STALE",
            Self::DigestMismatch => "DIGEST_MISMATCH",
            Self::ApprovalRequired(_) => "APPROVAL_REQUIRED",
            Self::Code { code, .. } => code,
        }
    }

    pub(crate) fn approval(&self) -> Option<&ApprovalRequest> {
        match self {
            Self::ApprovalRequired(approval) => Some(approval),
            Self::Code { approval, .. } => approval.as_ref(),
            _ => None,
        }
    }

    pub(crate) fn diagnostics(&self) -> &[ThemeDiagnostic] {
        match self {
            Self::Code { diagnostics, .. } => diagnostics,
            _ => &[],
        }
    }

    pub(crate) fn approval_required(native_injector: bool, executables: Vec<String>) -> Self {
        Self::ApprovalRequired(ApprovalRequest {
            native_injector,
            executables,
            complete: true,
        })
    }

    pub(crate) fn digest_mismatch() -> Self {
        Self::DigestMismatch
    }

    pub(crate) fn plan_blocked() -> Self {
        Self::PlanBlocked
    }

    pub(crate) fn plan_changed() -> Self {
        Self::PlanStale
    }

    pub(crate) fn run_in_use() -> Self {
        Self::new("RUN_ID_IN_USE")
    }

    pub(crate) fn backend_failed() -> Self {
        Self::new("BACKEND_FAILED")
    }

    pub(crate) fn clipboard_failed() -> Self {
        Self::new("CLIPBOARD_FAILED")
    }

    pub(crate) fn nxm_expired() -> Self {
        Self::new("NXM_EXPIRED")
    }

    pub(crate) fn log_open_failed() -> Self {
        Self::new("LOG_OPEN_FAILED")
    }

    pub(crate) fn link_open_failed() -> Self {
        Self::new("LINK_OPEN_FAILED")
    }

    pub(crate) fn cancelled() -> Self {
        Self::new("CANCELLED")
    }

    pub(crate) fn package_not_found() -> Self {
        Self::new("MOD_NOT_FOUND")
    }

    pub(crate) fn update_not_in_catalog() -> Self {
        Self::new("UPDATE_FAILED")
    }

    pub(crate) fn invalid_executable() -> Self {
        Self::new("INVALID_EXECUTABLE")
    }

    pub(crate) fn invalid_id() -> Self {
        Self::new("INVALID_ID")
    }

    pub(crate) fn theme_invalid() -> Self {
        Self::new("THEME_INVALID")
    }

    fn from_backend_error(error: &BackendError) -> Self {
        let code = if error.kind() == BackendErrorKind::Timeout {
            "BACKEND_TIMEOUT"
        } else {
            error.code().unwrap_or("BACKEND_FAILED")
        };
        let approval = error
            .approval()
            .map(ApprovalRequest::from)
            .or_else(|| match code {
                "NATIVE_INJECTOR_NOT_ALLOWED" => Some(ApprovalRequest::incomplete(true)),
                "APPROVAL_REQUIRED" => Some(ApprovalRequest::incomplete(false)),
                _ => None,
            });
        let diagnostics = if code == "THEME_INVALID" {
            sanitize(error.diagnostics())
        } else {
            Vec::new()
        };
        match (code, approval, diagnostics.is_empty()) {
            ("PLAN_BLOCKED", None, true) => Self::PlanBlocked,
            ("PLAN_STALE", None, true) => Self::PlanStale,
            ("DIGEST_MISMATCH", None, true) => Self::DigestMismatch,
            ("APPROVAL_REQUIRED", Some(approval), true) => Self::ApprovalRequired(approval),
            (_, approval, _) => Self::Code {
                code: code.to_string(),
                approval,
                diagnostics,
            },
        }
    }
}

impl From<anyhow::Error> for CommandError {
    fn from(error: anyhow::Error) -> Self {
        if let Some(backend) = error.downcast_ref::<BackendError>() {
            return Self::from_backend_error(backend);
        }
        Self::backend_failed()
    }
}

impl From<BackendError> for CommandError {
    fn from(error: BackendError) -> Self {
        Self::from_backend_error(&error)
    }
}

#[cfg(test)]
mod tests {
    use super::CommandError;
    use crate::backend::BackendError;
    use crate::backend::error::UncoveredApproval;

    #[test]
    fn cli_envelope_code_is_kept_without_cli_text() {
        let error = BackendError::refused_from_envelope_for_test(
            r#"{"error":"PLAN_BLOCKED","message":"secret detail"}"#,
        );
        let mapped = CommandError::from(error);
        assert_eq!(mapped, CommandError::PlanBlocked);
        assert_eq!(mapped.code(), "PLAN_BLOCKED");
        let serialized = serde_json::to_string(&mapped).expect("serializable error");
        assert_eq!(serialized, r#"{"code":"PLAN_BLOCKED"}"#);
        assert!(!serialized.contains("secret"));
    }

    #[test]
    fn timeout_and_unknown_failures_use_backend_codes() {
        let timeout = CommandError::from(BackendError::timeout_for_test());
        assert_eq!(timeout.code(), "BACKEND_TIMEOUT");
        let unknown = CommandError::from(BackendError::output_for_test());
        assert_eq!(unknown.code(), "BACKEND_FAILED");
        let wrapped = CommandError::from(anyhow::Error::new(BackendError::timeout_for_test()));
        assert_eq!(wrapped.code(), "BACKEND_TIMEOUT");
        let opaque = CommandError::from(anyhow::anyhow!("opaque transport failure"));
        assert_eq!(opaque.code(), "BACKEND_FAILED");
    }

    #[test]
    fn forged_plan_blocked_text_is_not_a_typed_plan_blocked_error() {
        let mapped = CommandError::from(anyhow::anyhow!("PLAN_BLOCKED: forged"));
        assert_eq!(mapped.code(), "BACKEND_FAILED");
        assert_eq!(mapped, CommandError::backend_failed());
    }

    #[test]
    fn plan_blocked_is_a_typed_variant_with_the_stable_wire_code() {
        let mapped = CommandError::plan_blocked();
        assert_eq!(mapped, CommandError::PlanBlocked);
        assert_eq!(mapped.code(), "PLAN_BLOCKED");
        assert!(mapped.approval().is_none());
        assert!(mapped.diagnostics().is_empty());
        let json = serde_json::to_value(&mapped).expect("serializable error");
        assert_eq!(json, serde_json::json!({"code": "PLAN_BLOCKED"}));
        assert!(json.get("message").is_none());
    }

    #[test]
    fn plan_changed_and_digest_mismatch_are_typed_variants() {
        assert_eq!(CommandError::plan_changed(), CommandError::PlanStale);
        assert_eq!(CommandError::plan_changed().code(), "PLAN_STALE");
        assert_eq!(
            CommandError::digest_mismatch(),
            CommandError::DigestMismatch
        );
        assert_eq!(CommandError::digest_mismatch().code(), "DIGEST_MISMATCH");
    }

    #[test]
    fn a_changed_plan_maps_to_plan_stale() {
        let mapped = CommandError::plan_changed();
        assert_eq!(mapped.code(), "PLAN_STALE");
    }

    #[test]
    fn an_approval_refusal_keeps_the_uncovered_executables() {
        let error = BackendError::refused_from_envelope_for_test(
            r#"{"error":"APPROVAL_REQUIRED","uncovered":{"native_injector":false,"executables":["tools/helper.exe"]}}"#,
        );
        let mapped = CommandError::from(error);
        assert_eq!(mapped.code(), "APPROVAL_REQUIRED");
        let approval = mapped
            .approval()
            .expect("an approval refusal names its capabilities");
        assert!(!approval.native_injector);
        assert_eq!(approval.executables, ["tools/helper.exe"]);
        assert!(approval.complete);
        let json = serde_json::to_value(&mapped).expect("serializable error");
        assert_eq!(json["approval"]["nativeInjector"], false);
        assert_eq!(json["approval"]["executables"][0], "tools/helper.exe");
        assert_eq!(json["approval"]["complete"], true);
    }

    #[test]
    fn a_progress_refusal_keeps_the_native_flag_and_every_executable() {
        let error = BackendError::refused_for_test(
            "NATIVE_INJECTOR_NOT_ALLOWED",
            Some(UncoveredApproval {
                native_injector: true,
                executables: vec![
                    "tools/native-helper.exe".into(),
                    "engine/tools/inject.exe".into(),
                ],
                complete: true,
            }),
        );
        let mapped = CommandError::from(error);
        assert_eq!(mapped.code(), "NATIVE_INJECTOR_NOT_ALLOWED");
        let approval = mapped
            .approval()
            .expect("the refusal names both capabilities");
        assert!(approval.native_injector);
        assert_eq!(
            approval.executables,
            ["tools/native-helper.exe", "engine/tools/inject.exe"]
        );
        assert!(approval.complete);
        let json = serde_json::to_value(&mapped).expect("serializable error");
        assert_eq!(json["approval"]["nativeInjector"], true);
        assert_eq!(
            json["approval"]["executables"],
            serde_json::json!(["tools/native-helper.exe", "engine/tools/inject.exe"])
        );
        assert_eq!(json["approval"]["complete"], true);
    }

    #[test]
    fn a_refusal_without_executables_marks_the_approval_incomplete() {
        let error = BackendError::refused_for_test("NATIVE_INJECTOR_NOT_ALLOWED", None);
        let mapped = CommandError::from(error);
        let approval = mapped.approval().expect("the refusal names native code");
        assert!(approval.native_injector);
        assert!(approval.executables.is_empty());
        assert!(!approval.complete);
    }

    #[test]
    fn a_native_injector_refusal_names_the_native_capability() {
        let error = BackendError::refused_from_envelope_for_test(
            r#"{"error":"NATIVE_INJECTOR_NOT_ALLOWED","package":"main/game/mod","flag":"--allow-native-injector"}"#,
        );
        let mapped = CommandError::from(error);
        assert_eq!(mapped.code(), "NATIVE_INJECTOR_NOT_ALLOWED");
        let approval = mapped.approval().expect("the refusal names native code");
        assert!(approval.native_injector);
        assert!(approval.executables.is_empty());
        assert!(!approval.complete);
    }

    #[test]
    fn other_failures_carry_no_approval() {
        let mapped = CommandError::from(BackendError::refused_from_envelope_for_test(
            r#"{"error":"CONFLICT","message":"secret"}"#,
        ));
        assert_eq!(mapped.code(), "CONFLICT");
        assert!(mapped.approval().is_none());
        let serialized = serde_json::to_value(&mapped).expect("serializable error");
        assert!(serialized.get("approval").is_none());
        assert!(serialized.get("message").is_none());
    }

    #[test]
    fn state_schema_mismatch_maps_without_leaking_cli_text() {
        let mapped = CommandError::from(BackendError::refused_from_envelope_for_test(
            r#"{"error":"STATE_SCHEMA_MISMATCH","message":"C:\\secret\\state.sqlite"}"#,
        ));
        assert_eq!(mapped.code(), "STATE_SCHEMA_MISMATCH");
        let serialized = serde_json::to_string(&mapped).expect("serializable error");
        assert!(!serialized.contains("secret"));
    }
}
