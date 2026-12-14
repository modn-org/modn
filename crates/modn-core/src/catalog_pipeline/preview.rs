//! Run the game module's install preview for the releases of one plan.
//!
//! The preview uses the existing `planning` entry points and the module's
//! declared `content_root`, exactly as the install command does. It executes
//! the game module and reads the archives, but it writes nothing and never
//! prompts. Every preview call of the catalog pipeline lives here, so a future
//! module-selection change touches one file.

use super::consent::{ApprovalResolution, ExecutableApproval};
use super::digest::ReleasePreview;
use super::plan::{CatalogPlan, PlanKind, PlannedRelease};
use crate::approval::Capabilities;
use crate::content_root::appdata_directory;
use crate::game_modules::{content_root_spec, ModuleSelection};
use crate::manager_roots::ManagerRoots;
use crate::planning::{preview, InstallPlan, PlanRequest, PreviewMode};
use crate::state::Store;
use crate::transactions::CatalogReference;
use anyhow::{bail, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Preview every member of `plan` that has an archive.
///
/// `archives` names the verified archive of each member, keyed by its
/// `bucket/game/mod` reference. [`CatalogPlan::members`] names the releases
/// this installation would place, dependencies first and the selected release
/// last. A member without an archive is skipped; the caller refuses it
/// separately. The game module's `plan(files)` and declared `content_root` run
/// through the existing `planning` functions. A store names the files the
/// active profile already owns, so a destination those files hold becomes a
/// planned override instead of a blocker.
///
/// # Errors
///
/// Returns the refusal of a shared archive that cannot be merged, the error of
/// the game module, or the error of an archive inspection.
pub fn preview_catalog_install(
    store: Option<&Store>,
    roots: &ManagerRoots,
    plan: &CatalogPlan,
    archives: &BTreeMap<String, PathBuf>,
    approvals: &[ExecutableApproval],
) -> Result<Vec<ReleasePreview>> {
    let mut previews = Vec::new();
    for planned in plan.members()? {
        let reference = planned.package.reference();
        let key = reference.to_string();
        let Some(archive) = archives.get(&key) else {
            continue;
        };
        let approved = approved_for(&reference, approvals);
        previews.push(ReleasePreview {
            reference,
            plan: preview_release(
                store,
                roots,
                &plan.game_id,
                &plan.installation,
                archive,
                &approved,
            )?,
        });
    }
    Ok(previews)
}

/// Preview one release of `plan` from its archive.
///
/// The caller names the release and its verified archive, so this reads no
/// plan members and refuses nothing about the rest of the plan. A dry run uses
/// it to preview the selected release before any other archive is available.
///
/// # Errors
///
/// Returns the error of the game module or of the archive inspection.
pub fn preview_catalog_release(
    store: Option<&Store>,
    roots: &ManagerRoots,
    plan: &CatalogPlan,
    reference: &CatalogReference,
    archive: &Path,
    approved: &[String],
) -> Result<ReleasePreview> {
    Ok(ReleasePreview {
        reference: reference.clone(),
        plan: preview_release(
            store,
            roots,
            &plan.game_id,
            &plan.installation,
            archive,
            approved,
        )?,
    })
}

/// Preview the selected release of `plan` when its archive is already available.
///
/// Returns `None` when the selected release has no served archive. The
/// selected release is the last entry of the plan order.
///
/// # Errors
///
/// Returns the error of the game module or of the archive inspection.
///
/// # Panics
///
/// Panics when the plan order is empty. The planner always appends the
/// selected release.
pub fn preview_selected_release(
    store: Option<&Store>,
    roots: &ManagerRoots,
    plan: &CatalogPlan,
    approved: &[String],
) -> Result<Option<ReleasePreview>> {
    let selected = plan
        .order
        .last()
        .expect("catalog plan ends with the selected release");
    let Some(served) = &selected.served else {
        return Ok(None);
    };
    let preview =
        preview_catalog_release(store, roots, plan, &plan.selected, &served.path, approved)?;
    Ok(Some(preview))
}

/// The declared executables a speculative preview actually places.
///
/// A manifest declaration only names a path; the preview proves whether the
/// archive writes it.
#[must_use]
pub fn present_executables(declared: &[String], destinations: &[&str]) -> BTreeSet<String> {
    declared
        .iter()
        .filter(|path| destinations.contains(&path.as_str()))
        .cloned()
        .collect()
}

/// The approval evidence of the selected release of `plan`, with its preview.
///
/// The caller names the explicit `--allow-executable` paths and the command
/// flags. A speculative preview with every declared executable approved
/// decides which declared paths the archive places; the returned preview uses
/// only the paths the stored approval and the flags already cover.
///
/// # Errors
///
/// Returns the error of a game module preview or of an archive inspection.
///
/// # Panics
///
/// Panics when the plan order is empty. The planner always appends the
/// selected release.
pub fn resolve_selected_approval(
    store: Option<&Store>,
    roots: &ManagerRoots,
    plan: &CatalogPlan,
    explicit: &[String],
    flags: &Capabilities,
) -> Result<SelectedApproval> {
    let planned = plan
        .order
        .last()
        .expect("catalog plan ends with the selected release");
    let candidate = candidate_executables(explicit, &planned.package.package.executables);
    let candidate_preview = if candidate.is_empty() {
        None
    } else {
        preview_selected_release(store, roots, plan, &candidate)?
    };
    let needed = presented_capabilities(planned, candidate_preview.as_ref());
    let resolution =
        ApprovalResolution::new(plan.selected.clone(), needed, planned.stored.clone(), flags);
    let preview = preview_selected_release(store, roots, plan, &resolution.approved_executables())?;
    Ok(SelectedApproval {
        resolution,
        preview,
    })
}

/// The approval evidence of one selected release and the preview that used its covered paths.
#[non_exhaustive]
pub struct SelectedApproval {
    /// The capability resolution of the selected release.
    pub resolution: ApprovalResolution,
    /// The preview with the covered executable paths approved, when an archive served.
    pub preview: Option<ReleasePreview>,
}

/// The explicit paths plus every declared path, without duplicates.
pub(crate) fn candidate_executables(explicit: &[String], declared: &[String]) -> Vec<String> {
    let mut candidate = explicit.to_vec();
    for path in declared {
        if !candidate.contains(path) {
            candidate.push(path.clone());
        }
    }
    candidate
}

/// The capabilities a speculative preview proves, or none before a preview.
fn presented_capabilities(
    planned: &PlannedRelease,
    preview: Option<&ReleasePreview>,
) -> Capabilities {
    let present = preview.map_or_else(BTreeSet::new, |preview| {
        let destinations: Vec<&str> = preview
            .plan
            .operations
            .iter()
            .map(|operation| operation.destination.as_str())
            .collect();
        present_executables(&planned.package.package.executables, &destinations)
    });
    Capabilities::new(planned.package.package.native_injector, present)
}

/// Preview one release's archive with the selected game module.
pub(crate) fn preview_release(
    store: Option<&Store>,
    roots: &ManagerRoots,
    game_id: &str,
    installation: &Path,
    archive: &Path,
    approved: &[String],
) -> Result<InstallPlan> {
    let selection = ModuleSelection::resolve(roots, game_id)?;
    let appdata = match content_root_spec(&selection)? {
        Some(_) => Some(appdata_directory()?),
        None => None,
    };
    preview(
        &PlanRequest::new(roots, game_id, installation, archive)
            .with_store(store)
            .with_appdata(appdata.as_deref())
            .with_approved(approved),
    )
}

/// Preview one update's archive with the paths of the installed release removed.
///
/// The game module plans as if `UpdatePlan::replaced` were already gone, so an
/// exclusive folder is claimed again. Installation revalidates the proposal
/// against the real disk after it removes them. A store names the files the
/// active profile already owns; the claims of the package the update replaces
/// stay its own.
///
/// # Errors
///
/// Returns an error for a plan that is not an update, the error of the game
/// module, or the error of the archive inspection.
pub fn preview_catalog_update(
    store: Option<&Store>,
    roots: &ManagerRoots,
    plan: &CatalogPlan,
    archive: &Path,
    approved: &[String],
) -> Result<ReleasePreview> {
    let PlanKind::Update(update) = &plan.kind else {
        bail!("the plan is not an update");
    };
    Ok(ReleasePreview {
        reference: plan.selected.clone(),
        plan: preview_update(
            store,
            roots,
            &plan.game_id,
            &plan.installation,
            archive,
            approved,
            &update.replaced,
            Some(&update.installed.id),
        )?,
    })
}

/// Preview one archive as an update that replaces `replaced`.
#[expect(
    clippy::too_many_arguments,
    reason = "the preview names the store, the replaced package and the update inputs explicitly"
)]
pub(crate) fn preview_update(
    store: Option<&Store>,
    roots: &ManagerRoots,
    game_id: &str,
    installation: &Path,
    archive: &Path,
    approved: &[String],
    replaced: &[String],
    replaced_package: Option<&str>,
) -> Result<InstallPlan> {
    let selection = ModuleSelection::resolve(roots, game_id)?;
    let appdata = match content_root_spec(&selection)? {
        Some(_) => Some(appdata_directory()?),
        None => None,
    };
    preview(
        &PlanRequest::new(roots, game_id, installation, archive)
            .with_mode(PreviewMode::Update {
                replaced,
                replaced_package,
            })
            .with_store(store)
            .with_appdata(appdata.as_deref())
            .with_approved(approved),
    )
}

/// The executable paths that `approvals` grant for one release.
pub(crate) fn approved_for(
    reference: &CatalogReference,
    approvals: &[ExecutableApproval],
) -> Vec<String> {
    approvals
        .iter()
        .filter(|approval| approval.reference == *reference)
        .flat_map(|approval| approval.executables.iter().cloned())
        .collect()
}
