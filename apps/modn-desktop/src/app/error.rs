use super::theme_diagnostics::{ThemeDiagnostic, sanitize};
use crate::backend::error::UncoveredApproval;
use crate::backend::{BackendError, BackendErrorKind};
use serde::Serialize;
use serde_json::Value;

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
    pub(crate) message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) approval: Option<ApprovalRequest>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) diagnostics: Vec<ThemeDiagnostic>,
}

impl CommandError {
    pub(crate) fn new(code: &str) -> Self {
        Self {
            code: code.to_string(),
            message: short_message(code).to_string(),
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
        Self {
            code: "DIGEST_MISMATCH".to_string(),
            message: "The archive changed after review. Choose it and try again.".to_string(),
            approval: None,
            diagnostics: Vec::new(),
        }
    }

    pub(crate) fn plan_changed() -> Self {
        Self {
            code: "PLAN_STALE".to_string(),
            message: "The plan changed since it was made. Run the operation again.".to_string(),
            approval: None,
            diagnostics: Vec::new(),
        }
    }

    pub(crate) fn run_in_use() -> Self {
        Self {
            code: "RUN_ID_IN_USE".to_string(),
            message: "Another operation is already using this run.".to_string(),
            approval: None,
            diagnostics: Vec::new(),
        }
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
        Self {
            code: "INVALID_EXECUTABLE".to_string(),
            message:
                "Executable approval paths must be game-relative, non-empty, and must not start with '-'."
                    .to_string(),
            approval: None,
            diagnostics: Vec::new(),
        }
    }

    pub(crate) fn invalid_id() -> Self {
        Self {
            code: "INVALID_ID".to_string(),
            message: "Ids must be lowercase, hyphen-separated and at most 64 characters."
                .to_string(),
            approval: None,
            diagnostics: Vec::new(),
        }
    }

    pub(crate) fn theme_invalid() -> Self {
        Self {
            code: "THEME_INVALID".to_string(),
            message: "The selected theme has no usable asset directory.".to_string(),
            approval: None,
            diagnostics: Vec::new(),
        }
    }
}

impl From<anyhow::Error> for CommandError {
    fn from(error: anyhow::Error) -> Self {
        let code = classify(&error);
        let mut mapped = Self::new(&code);
        mapped.approval = approval_from_error(&error);
        mapped.diagnostics = diagnostics_from_error(&error);
        mapped
    }
}

impl From<BackendError> for CommandError {
    fn from(error: BackendError) -> Self {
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

pub(crate) fn plan_blocked() -> anyhow::Error {
    anyhow::anyhow!("PLAN_BLOCKED: Modn blocked this operation")
}

fn approval_from_error(error: &anyhow::Error) -> Option<ApprovalRequest> {
    let text = format!("{error:#}");
    let object = first_error_envelope(&text)?;
    let code = object.get("error").and_then(Value::as_str)?;
    if let Some(uncovered) = object.get("uncovered").and_then(Value::as_object) {
        let native_injector = uncovered
            .get("native_injector")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let executables: Vec<String> = uncovered
            .get("executables")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        if native_injector || !executables.is_empty() {
            return Some(ApprovalRequest {
                native_injector,
                executables,
                complete: uncovered.contains_key("executables"),
            });
        }
    }
    if code == "NATIVE_INJECTOR_NOT_ALLOWED" {
        return Some(ApprovalRequest::incomplete(true));
    }
    None
}

fn diagnostics_from_error(error: &anyhow::Error) -> Vec<ThemeDiagnostic> {
    let text = format!("{error:#}");
    let Some(object) = first_error_envelope(&text) else {
        return Vec::new();
    };
    if object.get("error").and_then(Value::as_str) != Some("THEME_INVALID") {
        return Vec::new();
    }
    object
        .get("diagnostics")
        .and_then(Value::as_array)
        .map(|items| sanitize(items))
        .unwrap_or_default()
}

fn classify(error: &anyhow::Error) -> String {
    let text = format!("{error:#}");
    if text.contains("Backend exceeded 60 seconds") {
        return "BACKEND_TIMEOUT".to_string();
    }
    if text.starts_with("PLAN_BLOCKED:") {
        return "PLAN_BLOCKED".to_string();
    }
    error_code_from_json(&text).unwrap_or_else(|| "BACKEND_FAILED".to_string())
}

fn error_code_from_json(text: &str) -> Option<String> {
    first_error_envelope(text).and_then(|object| {
        object
            .get("error")
            .and_then(Value::as_str)
            .map(str::to_string)
    })
}

fn first_error_envelope(text: &str) -> Option<serde_json::Map<String, Value>> {
    let mut rest = text;
    while let Some(index) = rest.find('{') {
        let candidate = &rest[index..];
        let mut values = serde_json::Deserializer::from_str(candidate).into_iter::<Value>();
        if let Some(Ok(Value::Object(object))) = values.next()
            && let Some(code) = object.get("error").and_then(Value::as_str)
            && is_code(code)
        {
            return Some(object);
        }
        rest = &candidate[1..];
    }
    None
}

fn is_code(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= 64
        && code
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
}

fn short_message(code: &str) -> &'static str {
    match code {
        "BACKEND_TIMEOUT" => "The operation took too long. Check diagnostics before trying again.",
        "BACKEND_FAILED" => "The operation could not be completed.",
        "MOD_NOT_FOUND" => "The catalog does not list that package.",
        "PACKAGE_NOT_FOUND" => "Modn could not find this installed package.",
        "UPDATE_FAILED" => "This package cannot be updated from the catalog.",
        "PLAN_BLOCKED" => "Modn blocked this operation. Open details for the reason.",
        "PLAN_STALE" => "The plan changed since it was made. Run the operation again.",
        "CONFLICT" => "Another package owns these files.",
        "APPROVAL_REQUIRED" => "This change needs your approval.",
        "NATIVE_INJECTOR_NOT_ALLOWED" => "This mod runs native code and needs your approval.",
        "PENDING_TRANSACTION" => "An earlier operation needs recovery.",
        "THEME_INVALID" => "The theme was refused. Its diagnostics name each problem.",
        "STATE_ERROR" | "IO_ERROR" => "Modn could not read or write its files.",
        "STATE_SCHEMA_MISMATCH" => {
            "Your Modn state database was created by another version of Modn. Move state.sqlite aside to start fresh, or check log.txt for details."
        }
        "DOWNLOAD_FAILED" => {
            "Modn could not download this archive. Check your connection or Nexus sign-in."
        }
        "AUTH_FAILED" => "Modn could not authenticate with Nexus Mods. Check your Nexus API key.",
        "BUCKET_FAILED" => "Modn could not read the mod catalog. Update buckets and try again.",
        "CATALOG_UNREACHABLE" => {
            "Modn could not reach this mod catalog. Check your internet connection and try again."
        }
        "GIT_SOURCE_FETCH_FAILED" => {
            "Modn could not fetch this mod from Git. Make sure Git is installed and check your connection."
        }
        "GIT_SOURCE_COMMIT_MISMATCH" => {
            "The downloaded Git revision did not match the catalog pin."
        }
        "GIT_SOURCE_UNSUPPORTED_ENTRY" => {
            "The Git repository contains an entry Modn cannot install."
        }
        "LAUNCH_START_FAILED" | "PLAY_FAILED" => "Modn could not start the game.",
        "LAUNCH_TARGET_UNSAFE" => "Modn refused to launch an unsafe or missing game target.",
        "ADOPT_FAILED" => "Modn could not adopt the existing files into managed state.",
        "MEDIA_INVALID" => "A preview image failed validation and could not be loaded.",
        "COLLECTION_NOT_FOUND" => "Modn could not find this collection in the catalog.",
        "PACK_SIGNATURE_INVALID" => "This modpack signature could not be verified.",
        "SEARCH_FAILED" => "Modn could not search the catalog.",
        "PIN_FAILED" => "Modn could not update the pin state for this package.",
        "INVALID_ARGUMENTS" => "Modn rejected invalid parameters for this operation.",
        "CANCELLED" => "The operation was cancelled.",
        "CLIPBOARD_FAILED" => "Modn could not copy diagnostics to the clipboard.",
        "LOG_OPEN_FAILED" => "Modn could not open the diagnostics log folder.",
        "NXM_EXPIRED" => "Modn no longer holds that Nexus link. Click it again on Nexus Mods.",
        _ => "The operation could not be completed.",
    }
}

#[cfg(test)]
mod tests {
    use super::CommandError;
    use crate::backend::error::UncoveredApproval;

    #[test]
    fn cli_envelope_code_is_kept_without_cli_text() {
        let error = anyhow::anyhow!(
            "Backend refused (exit 1): {{\"error\":\"PLAN_BLOCKED\",\"message\":\"secret detail\"}}\n"
        );
        let mapped = CommandError::from(error);
        assert_eq!(mapped.code, "PLAN_BLOCKED");
        assert!(!mapped.message.contains("secret"));
    }

    #[test]
    fn timeout_and_unknown_failures_use_backend_codes() {
        let timeout = CommandError::from(anyhow::anyhow!(
            "Backend exceeded 60 seconds. A write may need recovery"
        ));
        assert_eq!(timeout.code, "BACKEND_TIMEOUT");
        let unknown = CommandError::from(anyhow::anyhow!("opaque transport failure"));
        assert_eq!(unknown.code, "BACKEND_FAILED");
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
        assert!(mapped.message.contains("Run the operation again"));
    }

    #[test]
    fn an_approval_refusal_keeps_the_uncovered_executables() {
        let error = anyhow::anyhow!(
            "Backend refused (exit 1): {{\"error\":\"APPROVAL_REQUIRED\",\"uncovered\":{{\"native_injector\":false,\"executables\":[\"tools/helper.exe\"]}}}}\n"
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
        let error = crate::backend::BackendError::refused_for_test(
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
        let error =
            crate::backend::BackendError::refused_for_test("NATIVE_INJECTOR_NOT_ALLOWED", None);
        let approval = CommandError::from(error)
            .approval
            .expect("the refusal names native code");
        assert!(approval.native_injector);
        assert!(approval.executables.is_empty());
        assert!(!approval.complete);
    }

    #[test]
    fn a_native_injector_refusal_names_the_native_capability() {
        let error = anyhow::anyhow!(
            "Backend refused (exit 1): {{\"error\":\"NATIVE_INJECTOR_NOT_ALLOWED\",\"package\":\"main/game/mod\",\"flag\":\"--allow-native-injector\"}}"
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
        let mapped = CommandError::from(anyhow::anyhow!(
            "Backend refused (exit 1): {{\"error\":\"CONFLICT\",\"message\":\"secret\"}}"
        ));
        assert_eq!(mapped.code, "CONFLICT");
        assert!(mapped.approval.is_none());
        let serialized = serde_json::to_value(&mapped).expect("serializable error");
        assert!(serialized.get("approval").is_none());
    }

    #[test]
    fn state_schema_mismatch_maps_without_leaking_cli_text() {
        let mapped = CommandError::from(anyhow::anyhow!(
            "Backend refused (exit 1): {{\"error\":\"STATE_SCHEMA_MISMATCH\",\"message\":\"C:\\\\secret\\\\state.sqlite\"}}\n"
        ));
        assert_eq!(mapped.code, "STATE_SCHEMA_MISMATCH");
        assert!(mapped.message.contains("state.sqlite"));
        assert!(!mapped.message.contains("secret"));
    }
}
