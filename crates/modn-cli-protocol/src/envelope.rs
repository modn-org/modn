//! The JSON error envelope the CLI writes to stderr when it refuses a call.

use serde_json::Value;

/// Capabilities a refusal left uncovered, kept exact so a host can ask for
/// precisely the missing approvals.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UncoveredApproval {
    pub native_injector: bool,
    pub executables: Vec<String>,
    /// Whether the envelope listed every uncovered executable.
    pub complete: bool,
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

/// A structured CLI refusal: a stable error code, the uncovered approvals it
/// names, and diagnostics for the codes that carry them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErrorEnvelope {
    pub code: String,
    pub approval: Option<UncoveredApproval>,
    pub diagnostics: Vec<Value>,
}

fn is_code(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= 64
        && code
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
}

impl ErrorEnvelope {
    /// Parses an error envelope from a decoded JSON value.
    ///
    /// Returns `None` when the value carries no well-formed `error` code.
    /// Theme diagnostics are kept only for `THEME_INVALID`; every other code
    /// drops its `diagnostics` key.
    #[must_use]
    pub fn parse(value: &Value) -> Option<Self> {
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
    fn non_envelope_values_do_not_parse() {
        for value in [
            json!({"phase": "commit"}),
            json!({"error": 41}),
            json!(["PLAN_BLOCKED"]),
            json!("PLAN_BLOCKED"),
            Value::Null,
        ] {
            assert!(
                ErrorEnvelope::parse(&value).is_none(),
                "value must not parse as an envelope: {value}"
            );
        }
    }
}
