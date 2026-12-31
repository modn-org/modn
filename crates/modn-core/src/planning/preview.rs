use super::{
    resolve, InstallPlan, PlanIssue, PlanRequest, PlanStatus, PreviewMode, ResolveRequest,
};

mod fomod;
pub use fomod::{preview_fomod_install, FomodPreview};

/// Preview the archive named by `request` through the selected game module.
///
/// A reviewable proposal is not an approval to write game files. Adoption
/// previews ignore any store and approved executables: they permit existing
/// targets, grant no write authority, and clear no exclusive directory.
///
/// # Errors
///
/// Returns the error of the game module, a filesystem failure, or an archive
/// inspection failure.
pub fn preview(request: &PlanRequest<'_>) -> anyhow::Result<InstallPlan> {
    let inspection = crate::archive::inspect(request.archive)?;
    let (approved, replaced, replaced_package, store) = match &request.mode {
        PreviewMode::Install => (request.approved, [].as_slice(), None, request.store),
        PreviewMode::Update {
            replaced,
            replaced_package,
        } => (
            request.approved,
            *replaced,
            *replaced_package,
            request.store,
        ),
        PreviewMode::Adoption => (&[] as &[String], &[] as &[String], None, None),
    };
    let resolve_request =
        ResolveRequest::new(request.roots, request.game_id, &inspection, request.game)
            .with_store(store)
            .with_appdata(request.appdata)
            .with_approved(approved)
            .with_replaced(replaced, replaced_package);
    let resolve_request = ResolveRequest {
        settings_store: request.settings_store.or(request.store),
        ..resolve_request
    };
    let mut proposal = resolve(&resolve_request)?;
    block_uninstallable(&mut proposal, inspection.format.is_installable());
    if matches!(request.mode, PreviewMode::Adoption) {
        proposal.blockers.retain(|issue| {
            !matches!(
                issue.code.as_str(),
                "EXISTING_FILE" | "REDMOD_DESTINATION_OCCUPIED"
            )
        });
        for operation in &mut proposal.operations {
            operation.owned_directory = None;
        }
        proposal.status = if proposal.blockers.is_empty() {
            PlanStatus::Reviewable
        } else {
            PlanStatus::Blocked
        };
    }
    Ok(proposal)
}

pub(crate) fn block_uninstallable(proposal: &mut InstallPlan, installable: bool) {
    if !installable {
        proposal.status = PlanStatus::Blocked;
        proposal.blockers.push(PlanIssue {
            code: "NOT_INSTALLABLE".into(),
            message: "Only ZIP and 7z archives can be installed".into(),
            executable: None,
        });
    }
}
