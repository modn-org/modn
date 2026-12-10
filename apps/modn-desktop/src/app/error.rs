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

#[derive(Clone, Debug, Serialize)]
pub(crate) struct CommandError {
    pub(crate) code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) approval: Option<ApprovalRequest>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) diagnostics: Vec<ThemeDiagnostic>,
}

impl CommandError {
    pub(crate) fn new(code: &str) -> Self {
        Self {
            code: code.to_string(),
            approval: None,
            diagnostics: Vec::new(),
        }
    }

    pub(crate) fn approval_required(native_injector: bool, executables: Vec<String>) -> Self {
        let mut error = Self::new("APPROVAL_REQUIRED");
        error.approval = Some(ApprovalRequest {
            native_injector,
            executables,
            complete: true,
        });
        error
    }

    pub(crate) fn digest_mismatch() -> Self {
        Self::new("DIGEST_MISMATCH")
    }

    pub(crate) fn plan_changed() -> Self {
        Self::new("PLAN_STALE")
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
        let mut mapped = if error.kind() == BackendErrorKind::Timeout {
            Self::new("BACKEND_TIMEOUT")
        } else {
            Self::new(error.code().unwrap_or("BACKEND_FAILED"))
        };
        if let Some(approval) = error.approval() {
            mapped.approval = Some(ApprovalRequest::from(approval));
        } else if mapped.code == "NATIVE_INJECTOR_NOT_ALLOWED" {
            mapped.approval = Some(ApprovalRequest::incomplete(true));
        } else if mapped.code == "APPROVAL_REQUIRED" {
            mapped.approval = Some(ApprovalRequest::incomplete(false));
        }
        if mapped.code == "THEME_INVALID" {
            mapped.diagnostics = sanitize(error.diagnostics());
        }
        mapped
    }
}

impl From<anyhow::Error> for CommandError {
    fn from(error: anyhow::Error) -> Self {
        if let Some(backend) = error.downcast_ref::<BackendError>() {
            return Self::from_backend_error(backend);
        }
        if format!("{error:#}").starts_with("PLAN_BLOCKED:") {
            return Self::new("PLAN_BLOCKED");
        }
        Self::backend_failed()
    }
}

impl From<BackendError> for CommandError {
    fn from(error: BackendError) -> Self {
        Self::from_backend_error(&error)
    }
}

pub(crate) fn plan_blocked() -> anyhow::Error {
    anyhow::anyhow!("PLAN_BLOCKED: Modn blocked this operation")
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
        assert_eq!(mapped.code, "PLAN_BLOCKED");
        let serialized = serde_json::to_string(&mapped).expect("serializable error");
        assert!(!serialized.contains("secret"));
    }

    #[test]
    fn timeout_and_unknown_failures_use_backend_codes() {
        let timeout = CommandError::from(BackendError::timeout_for_test());
        assert_eq!(timeout.code, "BACKEND_TIMEOUT");
        let unknown = CommandError::from(BackendError::output_for_test());
        assert_eq!(unknown.code, "BACKEND_FAILED");
        let wrapped = CommandError::from(anyhow::Error::new(BackendError::timeout_for_test()));
        assert_eq!(wrapped.code, "BACKEND_TIMEOUT");
        let opaque = CommandError::from(anyhow::anyhow!("opaque transport failure"));
        assert_eq!(opaque.code, "BACKEND_FAILED");
    }

    #[test]
    fn plan_blocked_prefix_maps_to_the_stable_code() {
        let mapped = CommandError::from(super::plan_blocked());
        assert_eq!(mapped.code, "PLAN_BLOCKED");
    }

    #[test]
    fn a_changed_plan_maps_to_plan_stale() {
        let mapped = CommandError::plan_changed();
        assert_eq!(mapped.code, "PLAN_STALE");
    }

    #[test]
    fn an_approval_refusal_keeps_the_uncovered_executables() {
        let error = BackendError::refused_from_envelope_for_test(
            r#"{"error":"APPROVAL_REQUIRED","uncovered":{"native_injector":false,"executables":["tools/helper.exe"]}}"#,
        );
        let mapped = CommandError::from(error);
        assert_eq!(mapped.code, "APPROVAL_REQUIRED");
        let approval = mapped
            .approval
            .as_ref()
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
        assert_eq!(mapped.code, "NATIVE_INJECTOR_NOT_ALLOWED");
        let approval = mapped
            .approval
            .as_ref()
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
        let approval = CommandError::from(error)
            .approval
            .expect("the refusal names native code");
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
        assert_eq!(mapped.code, "NATIVE_INJECTOR_NOT_ALLOWED");
        let approval = mapped.approval.expect("the refusal names native code");
        assert!(approval.native_injector);
        assert!(approval.executables.is_empty());
        assert!(!approval.complete);
    }

    #[test]
    fn other_failures_carry_no_approval() {
        let mapped = CommandError::from(BackendError::refused_from_envelope_for_test(
            r#"{"error":"CONFLICT","message":"secret"}"#,
        ));
        assert_eq!(mapped.code, "CONFLICT");
        assert!(mapped.approval.is_none());
        let serialized = serde_json::to_value(&mapped).expect("serializable error");
        assert!(serialized.get("approval").is_none());
        assert!(serialized.get("message").is_none());
    }

    #[test]
    fn state_schema_mismatch_maps_without_leaking_cli_text() {
        let mapped = CommandError::from(BackendError::refused_from_envelope_for_test(
            r#"{"error":"STATE_SCHEMA_MISMATCH","message":"C:\\secret\\state.sqlite"}"#,
        ));
        assert_eq!(mapped.code, "STATE_SCHEMA_MISMATCH");
        let serialized = serde_json::to_string(&mapped).expect("serializable error");
        assert!(!serialized.contains("secret"));
    }
}
