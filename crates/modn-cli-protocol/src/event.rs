//! The `--progress json` event lines the CLI writes to stderr.

use serde::{Deserialize, Serialize};

/// One phase named by a progress event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Resolve,
    Download,
    Extract,
    Stage,
    Commit,
    Result,
}

impl Phase {
    /// The wire name of this phase, as written in the `phase` field.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Resolve => "resolve",
            Self::Download => "download",
            Self::Extract => "extract",
            Self::Stage => "stage",
            Self::Commit => "commit",
            Self::Result => "result",
        }
    }
}

/// How a CLI operation ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Succeeded,
    Failed,
    Cancelled,
}

impl Outcome {
    /// The wire name of this outcome, as written in the `outcome` field.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }
}

/// One `--progress json` event, serialized as one JSON object with a `phase`
/// field, for example `{"phase":"download","package":"main/game/mod","bytes":10,"total":4096}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "phase", rename_all = "snake_case")]
pub enum ProgressEvent {
    /// The operation resolves its target and plan.
    Resolve,
    /// An archive download advanced to `bytes` of `total`.
    Download {
        /// The package whose archive downloads.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        package: Option<String>,
        /// Bytes received so far.
        bytes: u64,
        /// The expected size, when the source states one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        total: Option<u64>,
    },
    /// Modn extracts an archive into manager-owned staging.
    Extract {
        /// The package whose archive extracts.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        package: Option<String>,
    },
    /// Modn verifies the staged content and records the staged transaction.
    Stage {
        /// The package whose content stages.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        package: Option<String>,
    },
    /// The commit point: Modn starts to change the game.
    Commit {
        /// The package that the commit changes.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        package: Option<String>,
    },
    /// The operation ended.
    Result {
        /// How it ended.
        outcome: Outcome,
        /// The error code when it did not succeed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
}

impl ProgressEvent {
    /// The phase this event reports.
    #[must_use]
    pub const fn phase(&self) -> Phase {
        match self {
            Self::Resolve => Phase::Resolve,
            Self::Download { .. } => Phase::Download,
            Self::Extract { .. } => Phase::Extract,
            Self::Stage { .. } => Phase::Stage,
            Self::Commit { .. } => Phase::Commit,
            Self::Result { .. } => Phase::Result,
        }
    }

    /// The catalog reference of the package this event names, when it has one.
    #[must_use]
    pub fn package(&self) -> Option<&str> {
        match self {
            Self::Resolve | Self::Result { .. } => None,
            Self::Download { package, .. }
            | Self::Extract { package }
            | Self::Stage { package }
            | Self::Commit { package } => package.as_deref(),
        }
    }
}

/// Parses one progress-event line.
///
/// Returns `None` for any line that is not a well-formed progress event: an
/// unknown phase or outcome, a download without `bytes`, a result without an
/// outcome, or text that is not JSON.
#[must_use]
pub fn parse_progress_line(line: &str) -> Option<ProgressEvent> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    serde_json::from_str(line).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_serialize_with_the_wire_shape() {
        let commit = ProgressEvent::Commit {
            package: Some("main/example/mod".to_owned()),
        };
        assert_eq!(
            serde_json::to_string(&commit).expect("event JSON"),
            r#"{"phase":"commit","package":"main/example/mod"}"#
        );
        let bare_commit = ProgressEvent::Commit { package: None };
        assert_eq!(
            serde_json::to_string(&bare_commit).expect("event JSON"),
            r#"{"phase":"commit"}"#,
            "an absent package is omitted, not null"
        );
        let succeeded = ProgressEvent::Result {
            outcome: Outcome::Succeeded,
            error: None,
        };
        assert_eq!(
            serde_json::to_string(&succeeded).expect("event JSON"),
            r#"{"phase":"result","outcome":"succeeded"}"#
        );
        let failed = ProgressEvent::Result {
            outcome: Outcome::Failed,
            error: Some("PLAN_BLOCKED".to_owned()),
        };
        assert_eq!(
            serde_json::to_string(&failed).expect("event JSON"),
            r#"{"phase":"result","outcome":"failed","error":"PLAN_BLOCKED"}"#
        );
    }

    #[test]
    fn cli_lines_parse_to_the_matching_variant() {
        let cases = [
            (r#"{"phase":"resolve"}"#, ProgressEvent::Resolve),
            (
                r#"{"phase":"download","package":"main/game/mod","bytes":0,"total":4096}"#,
                ProgressEvent::Download {
                    package: Some("main/game/mod".to_owned()),
                    bytes: 0,
                    total: Some(4096),
                },
            ),
            (
                r#"{"phase":"download","bytes":12,"total":null}"#,
                ProgressEvent::Download {
                    package: None,
                    bytes: 12,
                    total: None,
                },
            ),
            (
                r#"{"phase":"commit","package":null}"#,
                ProgressEvent::Commit { package: None },
            ),
            (
                r#"{"phase":"result","outcome":"cancelled","error":"CANCELLED"}"#,
                ProgressEvent::Result {
                    outcome: Outcome::Cancelled,
                    error: Some("CANCELLED".to_owned()),
                },
            ),
        ];
        for (line, expected) in cases {
            assert_eq!(parse_progress_line(line), Some(expected), "line: {line}");
        }
    }

    #[test]
    fn malformed_progress_lines_do_not_parse() {
        for line in [
            "",
            "   ",
            "not JSON",
            r#"{"phase":"unknown"}"#,
            r#"{"phase":"download","package":"main/game/mod"}"#,
            r#"{"phase":"download","bytes":"512"}"#,
            r#"{"phase":"result"}"#,
            r#"{"phase":"result","outcome":"unknown"}"#,
            r#"{"error":"PLAN_BLOCKED"}"#,
            r#"[1,2,3]"#,
            r#""commit""#,
        ] {
            assert!(
                parse_progress_line(line).is_none(),
                "line must not parse as progress: {line}"
            );
        }
    }

    #[test]
    fn accessors_report_phase_package_and_wire_names() {
        let download = ProgressEvent::Download {
            package: Some("main/game/mod".to_owned()),
            bytes: 5,
            total: None,
        };
        assert_eq!(download.phase(), Phase::Download);
        assert_eq!(download.phase().as_str(), "download");
        assert_eq!(download.package(), Some("main/game/mod"));

        let result = ProgressEvent::Result {
            outcome: Outcome::Cancelled,
            error: Some("CANCELLED".to_owned()),
        };
        assert_eq!(result.phase(), Phase::Result);
        assert_eq!(result.package(), None);
        assert_eq!(Outcome::Cancelled.as_str(), "cancelled");
        assert_eq!(Phase::Commit.as_str(), "commit");
    }
}
