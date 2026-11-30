//! Nexus Mods file-list parsing and selection.

use super::extract::VersionRule;
use super::glob::glob_matches;
use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Deserialize)]
struct FileEntry {
    file_id: u64,
    file_name: String,
    #[serde(default)]
    uploaded_timestamp: u64,
}

/// The newest Nexus file whose name matches the pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SelectedNexusFile {
    /// The numeric Nexus file ID.
    pub file_id: u64,
    /// The matching file name.
    pub file_name: String,
    /// The version a non-empty rule extracts from the file object.
    pub version: Option<String>,
}

/// Select the newest file whose name matches `file_pattern`.
///
/// Upload time is the Nexus `uploaded_timestamp`. Equal timestamps choose the
/// larger file ID, so a check is deterministic. A non-empty `rule` extracts
/// a version from the file object, with `version` as the default path.
///
/// # Errors
///
/// Returns an error for malformed JSON, when no file matches, or when the
/// rule extracts no version.
pub fn select_nexus_file(
    bytes: &[u8],
    file_pattern: &str,
    rule: VersionRule<'_>,
) -> Result<SelectedNexusFile> {
    let values: Vec<serde_json::Value> =
        serde_json::from_slice(bytes).context("invalid Nexus file list")?;
    let files = values
        .iter()
        .map(|value| FileEntry::deserialize(value).map(|file| (file, value)))
        .collect::<Result<Vec<_>, _>>()
        .context("invalid Nexus file list")?;
    let mut newest: Option<&(FileEntry, &serde_json::Value)> = None;
    for entry in &files {
        let file = &entry.0;
        if !glob_matches(file_pattern, &file.file_name) {
            continue;
        }
        let newer = newest.is_none_or(|(current, _)| {
            file.uploaded_timestamp > current.uploaded_timestamp
                || (file.uploaded_timestamp == current.uploaded_timestamp
                    && file.file_id > current.file_id)
        });
        if newer {
            newest = Some(entry);
        }
    }
    let (file, value) = newest.context(format!("no Nexus file matches {file_pattern}"))?;
    let version = if rule.is_empty() {
        None
    } else {
        Some(
            rule.extract(value, "version")
                .with_context(|| format!("Nexus file {}", file.file_name))?,
        )
    };
    Ok(SelectedNexusFile {
        file_id: file.file_id,
        file_name: file.file_name.clone(),
        version,
    })
}

#[cfg(test)]
mod tests {
    use super::select_nexus_file;
    use crate::checkver::VersionRule;

    fn files(value: serde_json::Value) -> Vec<u8> {
        serde_json::to_vec(&value).expect("fixture JSON")
    }

    #[test]
    fn checkver_nexus_selects_the_newest_matching_file() {
        let bytes = files(serde_json::json!([
            {"file_id": 10, "file_name": "Mod-1.0.7z", "uploaded_timestamp": 100},
            {"file_id": 20, "file_name": "Mod-2.0.7z", "uploaded_timestamp": 200},
            {"file_id": 30, "file_name": "Other-3.0.7z", "uploaded_timestamp": 300}
        ]));
        let selected = select_nexus_file(&bytes, "Mod-*.7z", VersionRule::default()).expect("file");
        assert_eq!(selected.file_id, 20);
        assert_eq!(selected.file_name, "Mod-2.0.7z");
    }

    #[test]
    fn checkver_nexus_breaks_a_timestamp_tie_by_file_id() {
        let bytes = files(serde_json::json!([
            {"file_id": 10, "file_name": "Mod-a.7z", "uploaded_timestamp": 100},
            {"file_id": 11, "file_name": "Mod-b.7z", "uploaded_timestamp": 100}
        ]));
        assert_eq!(
            select_nexus_file(&bytes, "Mod-?.7z", VersionRule::default())
                .expect("file")
                .file_id,
            11
        );
    }

    #[test]
    fn checkver_nexus_refuses_a_list_without_a_match() {
        let bytes = files(serde_json::json!([
            {"file_id": 10, "file_name": "other.zip", "uploaded_timestamp": 100}
        ]));
        let error = format!(
            "{:#}",
            select_nexus_file(&bytes, "Mod-*.7z", VersionRule::default()).unwrap_err()
        );
        assert!(error.contains("no Nexus file"), "{error}");
    }

    #[test]
    fn checkver_nexus_extracts_a_version_only_with_a_rule() {
        let bytes = files(serde_json::json!([
            {"file_id": 10, "file_name": "Mod-2.5.7z", "version": "2.5",
             "uploaded_timestamp": 100}
        ]));
        let plain = select_nexus_file(&bytes, "Mod-*.7z", VersionRule::default()).expect("file");
        assert_eq!(plain.version, None);
        let named = VersionRule::new(Some("file_name"), Some(r"Mod-(.+)\.7z"));
        let selected = select_nexus_file(&bytes, "Mod-*.7z", named).expect("file");
        assert_eq!(selected.version.as_deref(), Some("2.5"));
        let default = VersionRule::new(None, Some(r".+"));
        let selected = select_nexus_file(&bytes, "Mod-*.7z", default).expect("file");
        assert_eq!(selected.version.as_deref(), Some("2.5"));
    }
}
