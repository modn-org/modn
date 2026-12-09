use super::super::{
    issue, prohibited_archive_entry, prohibited_payload, resolve_with_claims,
    resolve_with_permissions, InstallPlan, PlanStatus,
};
use crate::error::{coded, ErrorCode};
use crate::fomod::{self, Choice, Selections};
use crate::manager_roots::ManagerRoots;
use crate::state::Store;
use anyhow::{Context, Result};
use serde::Serialize;
use std::path::Path;

/// A FOMOD installation preview: the plan and the installer choices behind it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct FomodPreview {
    /// A read-only plan whose sources are the real archive entries.
    pub plan: InstallPlan,
    /// The options chosen in each visible group, in installer order.
    pub choices: Vec<Choice>,
}

/// Preview `archive` through its FOMOD installer with `selections`.
///
/// The game module plans the installer output as its archive layout. Each
/// planned source then names the real archive entry, so the reviewed plan goes
/// through the same transaction, ownership and rollback path as any archive.
/// With `store`, the plan also lists the managed files it would replace.
/// Executable payloads are never approved through an installer.
pub fn preview_fomod_install(
    store: Option<&Store>,
    roots: &ManagerRoots,
    game_id: &str,
    game: &Path,
    archive: &Path,
    selections: &Selections,
    appdata: Option<&Path>,
) -> Result<FomodPreview> {
    let inspection = crate::archive::inspect(archive)?;
    let entry = fomod::locate(&inspection)?.ok_or_else(|| {
        coded(
            ErrorCode::InvalidArguments,
            "the archive has no FOMOD installer (fomod/ModuleConfig.xml)",
        )
    })?;
    let config = fomod::read_config(archive, &inspection, entry)?;
    let resolution = fomod::resolve(&inspection, entry, &config, selections)?;
    let output = resolution.virtual_inspection(&inspection);
    let mut plan = match store {
        Some(store) => resolve_with_claims(
            store,
            roots,
            game_id,
            &output,
            game,
            &[],
            &[],
            None,
            appdata,
        )?,
        None => resolve_with_permissions(roots, game_id, &output, game, &[], &[], appdata)?,
    };
    let sources = resolution.sources();
    let real = |entry: &str| -> Result<String> {
        sources
            .get(entry)
            .map(|source| (*source).to_owned())
            .with_context(|| format!("the plan names a file outside the FOMOD output: {entry}"))
    };
    for operation in &mut plan.operations {
        operation.source = real(&operation.source)?;
    }
    for skipped in &mut plan.skipped_generated_files {
        *skipped = real(skipped)?;
    }
    for entry in &mut plan.overrides {
        entry.archive_entry = real(&entry.archive_entry)?;
    }
    let mut push_executable_blocker = |message: String| {
        if !plan
            .blockers
            .iter()
            .any(|blocker| blocker.message == message)
        {
            issue(&mut plan.blockers, "EXECUTABLE_PAYLOAD", message);
        }
    };
    for operation in &plan.operations {
        if prohibited_payload(&operation.source) {
            push_executable_blocker(format!("Executable payload: {}", operation.source));
        }
        if prohibited_payload(&operation.destination) {
            push_executable_blocker(format!("Executable target: {}", operation.destination));
        }
    }
    for skipped in &plan.skipped_generated_files {
        if prohibited_payload(skipped) {
            push_executable_blocker(format!("Executable payload: {skipped}"));
        }
    }
    for file in &inspection.files {
        if prohibited_archive_entry(&file.entry) {
            push_executable_blocker(format!("Executable payload: {}", file.entry));
        }
    }
    if !inspection.format.is_installable() {
        issue(
            &mut plan.blockers,
            "NOT_INSTALLABLE",
            "Only ZIP and 7z archives can be installed",
        );
    }
    if !plan.blockers.is_empty() {
        plan.status = PlanStatus::Blocked;
    }
    Ok(FomodPreview {
        plan,
        choices: resolution.choices,
    })
}
