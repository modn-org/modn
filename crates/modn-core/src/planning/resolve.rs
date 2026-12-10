//! Resolution of untrusted module mappings into a read-only preview.
use super::destination::existing_destination_issue;
use super::types::{InstallPlan, PlanIssue, PlanStatus, PlannedFile};
use crate::archive::Inspection;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) fn prohibited_payload(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [
        ".exe", ".com", ".scr", ".hta", ".pif", ".cpl", ".msi", ".bat", ".cmd", ".ps1", ".vbs",
        ".lnk", ".url",
    ]
    .iter()
    .any(|suffix| lower.ends_with(suffix))
}
pub(crate) fn is_approvable_tool_executable(source: &str, destination: &str) -> bool {
    destination.ends_with(".exe")
        && destination.split('/').any(|part| part == "tools")
        && (source == destination || source.ends_with(&format!("/{destination}")))
}
pub(crate) fn prohibited_archive_entry(path: &str) -> bool {
    prohibited_payload(path) && !path.to_ascii_lowercase().ends_with(".ps1")
}
pub(crate) fn approved_tool_executable(
    source: &str,
    destination: &str,
    approved: &[String],
) -> bool {
    is_approvable_tool_executable(source, destination)
        && approved.iter().any(|path| path == destination)
}
pub(crate) fn is_replaced(replaced: &[String], relative: &str) -> bool {
    let key = crate::transactions::directory_candidate_key(relative);
    replaced.iter().any(|path| {
        let path = crate::transactions::directory_candidate_key(path);
        key == path || key.starts_with(&format!("{path}/"))
    })
}

pub(crate) fn insert_destination(
    targets: &mut BTreeSet<String>,
    root: &str,
    destination: &str,
) -> Option<&'static str> {
    let key = format!("{root}:{}", crate::transactions::ownership_key(destination));
    let mut ancestor = key.as_str();
    while let Some((parent, _)) = ancestor.rsplit_once('/') {
        if targets.contains(parent) {
            return Some("FILE_DIRECTORY_COLLISION");
        }
        ancestor = parent;
    }
    let prefix = format!("{key}/");
    if targets
        .range(prefix.clone()..)
        .next()
        .is_some_and(|v| v.starts_with(&prefix))
    {
        return Some("FILE_DIRECTORY_COLLISION");
    }
    if !targets.insert(key) {
        return Some("DUPLICATE_DESTINATION");
    }
    None
}

pub(crate) struct RequestedFile {
    pub(crate) source: String,
    pub(crate) destination: String,
    pub(crate) kind: String,
    pub(crate) package_root: String,
    pub(crate) owned_directory: Option<String>,
    pub(crate) root: crate::state::RootKind,
}
pub(crate) struct RequestedPlan {
    pub(crate) operations: Vec<RequestedFile>,
    pub(crate) blockers: Vec<(String, String)>,
    pub(crate) skipped_generated_files: Vec<String>,
    pub(crate) content_root: Option<(PathBuf, PathBuf)>,
}
pub(super) fn issue(issues: &mut Vec<PlanIssue>, code: &str, value: impl Into<String>) {
    issues.push(PlanIssue {
        code: code.into(),
        message: value.into(),
        executable: None,
    });
}
fn executable_issue(
    issues: &mut Vec<PlanIssue>,
    value: impl Into<String>,
    executable: Option<String>,
) {
    issues.push(PlanIssue {
        code: "EXECUTABLE_PAYLOAD".into(),
        message: value.into(),
        executable,
    });
}
/// Resolve untrusted module mappings into a read-only preview. Tool
/// executable permissions must come from a trusted caller, never from Lua.
pub fn resolve(
    roots: &crate::manager_roots::ManagerRoots,
    game_id: &str,
    inspection: &Inspection,
    game: &Path,
) -> anyhow::Result<InstallPlan> {
    resolve_with_permissions(roots, game_id, inspection, game, &[], &[], None)
}

pub(crate) fn resolve_with_permissions(
    roots: &crate::manager_roots::ManagerRoots,
    game_id: &str,
    inspection: &Inspection,
    game: &Path,
    approved: &[String],
    replaced: &[String],
    appdata: Option<&Path>,
) -> anyhow::Result<InstallPlan> {
    resolve_inner(
        roots, game_id, inspection, game, approved, replaced, appdata, None,
    )
}

/// Resolve a plan against the files the active profile's packages own on disk.
///
/// A destination that another member of the active profile owns is a planned
/// override, not an unmanaged file. The returned plan names the replaced
/// package and digest for every shared file. `replaced_package` names the
/// package an update withdraws, so its own claims are not overrides.
#[expect(
    clippy::too_many_arguments,
    reason = "the store-aware resolver names the same planning inputs plus the store"
)]
pub fn resolve_with_claims(
    store: &crate::state::Store,
    roots: &crate::manager_roots::ManagerRoots,
    game_id: &str,
    inspection: &Inspection,
    game: &Path,
    approved: &[String],
    replaced: &[String],
    replaced_package: Option<&str>,
    appdata: Option<&Path>,
) -> anyhow::Result<InstallPlan> {
    if !fs::symlink_metadata(game)?.file_type().is_dir() {
        anyhow::bail!("installation root must be a real directory, not a link");
    }
    let game = game.canonicalize()?;
    let managed = store.managed_claim_keys(&game, replaced_package)?;
    let mut plan = resolve_inner(
        roots,
        game_id,
        inspection,
        &game,
        approved,
        replaced,
        appdata,
        Some(&managed),
    )?;
    plan.overrides = store.claim_overrides(&game, &plan, replaced_package)?;
    Ok(plan)
}

#[expect(
    clippy::too_many_arguments,
    reason = "the resolver keeps each planning input explicit"
)]
fn resolve_inner(
    roots: &crate::manager_roots::ManagerRoots,
    game_id: &str,
    inspection: &Inspection,
    game: &Path,
    approved: &[String],
    replaced: &[String],
    appdata: Option<&Path>,
    managed: Option<&BTreeSet<String>>,
) -> anyhow::Result<InstallPlan> {
    use anyhow::bail;
    if !fs::symlink_metadata(game)?.file_type().is_dir() {
        bail!("installation root must be a real directory, not a link");
    }
    let game = game.canonicalize()?;
    let selection = crate::game_modules::ModuleSelection::resolve(roots, game_id)?;
    let proposed =
        crate::game_modules::policy::plan(&selection, &game, inspection, replaced, appdata)?;
    let (content_base, content_root) = proposed
        .content_root
        .as_ref()
        .map_or((None, None), |(base, root)| {
            (Some(base.clone()), Some(root.clone()))
        });
    let mut blockers = Vec::new();
    let mut sources = HashMap::new();
    let approved_sources: HashSet<_> = proposed
        .operations
        .iter()
        .filter(|operation| {
            approved_tool_executable(&operation.source, &operation.destination, approved)
        })
        .map(|operation| operation.source.as_str())
        .collect();
    let approvable_by_source: HashMap<&str, String> = proposed
        .operations
        .iter()
        .filter(|operation| {
            crate::archive::validated_name(&operation.destination)
                .is_ok_and(|normalized| normalized == operation.destination)
                && is_approvable_tool_executable(&operation.source, &operation.destination)
                && !approved.iter().any(|path| path == &operation.destination)
        })
        .map(|operation| (operation.source.as_str(), operation.destination.clone()))
        .collect();
    for entry in &inspection.files {
        sources.insert(entry.entry.as_str(), entry.bytes);
        if crate::archive::validated_name(&entry.entry).is_err() {
            issue(
                &mut blockers,
                "UNSAFE_SOURCE",
                format!("Unsafe archive entry: {}", entry.entry),
            );
        }
        if prohibited_archive_entry(&entry.entry)
            && !approved_sources.contains(entry.entry.as_str())
        {
            executable_issue(
                &mut blockers,
                format!("Executable payload: {}", entry.entry),
                approvable_by_source.get(entry.entry.as_str()).cloned(),
            );
        }
    }
    for (code, message) in proposed.blockers {
        if code.len() > 64
            || code.is_empty()
            || message.len() > 512
            || !code.bytes().all(|b| b.is_ascii_uppercase() || b == b'_')
        {
            issue(
                &mut blockers,
                "INVALID_POLICY_ISSUE",
                "Invalid module issue",
            );
        } else {
            issue(&mut blockers, &code, message);
        }
    }
    let mut skipped_generated_files = Vec::new();
    let mut skipped = HashSet::new();
    for source in proposed.skipped_generated_files {
        if !sources.contains_key(source.as_str()) || !skipped.insert(source.clone()) {
            issue(
                &mut blockers,
                "INVALID_SKIPPED_SOURCE",
                "Invalid generated output omission",
            );
        } else if prohibited_payload(&source) {
            issue(
                &mut blockers,
                "EXECUTABLE_PAYLOAD",
                format!("Executable payload: {source}"),
            );
        } else {
            skipped_generated_files.push(source);
        }
    }
    let mut operations = Vec::new();
    let mut selected_sources = HashSet::new();
    let mut destinations = BTreeSet::new();
    let mut root_key: Option<String> = None;
    let mut total = 0u64;
    for request in proposed.operations {
        if request.package_root.len() > 256
            || (!request.package_root.is_empty()
                && crate::archive::validated_name(&request.package_root).is_err())
        {
            issue(
                &mut blockers,
                "INVALID_PACKAGE_ROOT",
                "Invalid source package root",
            );
            continue;
        }
        if let Some(root) = &root_key {
            if root != &request.package_root {
                issue(
                    &mut blockers,
                    "MULTIPLE_PACKAGE_ROOTS",
                    "Multiple package variants",
                );
            }
        } else {
            root_key = Some(request.package_root.clone());
        }
        if !request.package_root.is_empty()
            && !request
                .source
                .starts_with(&format!("{}/", request.package_root))
        {
            issue(
                &mut blockers,
                "INVALID_PACKAGE_ROOT",
                "Source outside package root",
            );
            continue;
        }
        if request.destination.len() > 1024
            || !crate::archive::validated_name(&request.destination)
                .is_ok_and(|normalized| normalized == request.destination)
        {
            issue(
                &mut blockers,
                "INVALID_DESTINATION",
                format!("Unsafe target: {}", request.destination),
            );
            continue;
        }
        if (prohibited_payload(&request.source) || prohibited_payload(&request.destination))
            && !approved_tool_executable(&request.source, &request.destination, approved)
        {
            let executable = (is_approvable_tool_executable(&request.source, &request.destination)
                && !approved.iter().any(|path| path == &request.destination))
            .then(|| request.destination.clone());
            executable_issue(
                &mut blockers,
                format!("Executable target: {}", request.destination),
                executable,
            );
            continue;
        }
        if request.kind.is_empty()
            || request.kind.len() > 64
            || !request
                .kind
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            issue(&mut blockers, "INVALID_KIND", "Invalid operation kind");
            continue;
        }
        let Some(&bytes) = sources.get(request.source.as_str()) else {
            issue(
                &mut blockers,
                "UNKNOWN_SOURCE",
                format!("Unknown source: {}", request.source),
            );
            continue;
        };
        if skipped.contains(&request.source) {
            issue(
                &mut blockers,
                "INVALID_SKIPPED_SOURCE",
                "Source both selected and omitted",
            );
            continue;
        }
        if !selected_sources.insert(request.source.clone()) {
            issue(
                &mut blockers,
                "DUPLICATE_SOURCE",
                format!("Repeated source: {}", request.source),
            );
            continue;
        }
        if bytes > 4 * 1024 * 1024 * 1024 {
            issue(&mut blockers, "FILE_TOO_LARGE", "File exceeds 4 GiB");
        }
        total = total.saturating_add(bytes);
        if total > 8 * 1024 * 1024 * 1024 {
            issue(&mut blockers, "TOTAL_TOO_LARGE", "Total exceeds 8 GiB");
        }
        let root_label = request.root.label();
        if let Some(code) = insert_destination(&mut destinations, root_label, &request.destination)
        {
            issue(
                &mut blockers,
                code,
                format!("Duplicate or overlapping target: {}", request.destination),
            );
            continue;
        }
        let root_path = match request.root {
            crate::state::RootKind::Game => &game,
            crate::state::RootKind::Content => match &content_root {
                Some(root) => root,
                None => {
                    issue(
                        &mut blockers,
                        "CONTENT_ROOT_UNDECLARED",
                        "Content destination without a declared content_root",
                    );
                    continue;
                }
            },
        };
        let managed_file = managed.is_some_and(|keys| {
            keys.contains(&format!(
                "{root_label}:{}",
                crate::transactions::ownership_key(&request.destination)
            ))
        });
        if let Some(code) =
            existing_destination_issue(root_path, &request.destination, managed_file).filter(
                |&code| code != "EXISTING_FILE" || !is_replaced(replaced, &request.destination),
            )
        {
            issue(
                &mut blockers,
                code,
                format!("Occupied or unsafe target: {}", request.destination),
            );
        }
        operations.push(PlannedFile {
            source: request.source,
            destination: request.destination,
            bytes,
            kind: request.kind,
            owned_directory: request.owned_directory,
            root: request.root.label().to_owned(),
        });
    }
    if operations.is_empty() {
        issue(&mut blockers, "NO_INSTALLABLE_FILES", "No files selected");
    }
    if crate::archive::inspect(&inspection.archive)
        .map_or(true, |current| current.blake3 != inspection.blake3)
    {
        issue(
            &mut blockers,
            "SOURCE_CHANGED",
            "Source archive changed during resolution",
        );
    }
    Ok(InstallPlan {
        archive_blake3: inspection.blake3.clone(),
        game_installation: game,
        status: if blockers.is_empty() {
            PlanStatus::Reviewable
        } else {
            PlanStatus::Blocked
        },
        metadata_only: true,
        operations,
        blockers,
        skipped_generated_files,
        content_base,
        content_root,
        overrides: Vec::new(),
    })
}
