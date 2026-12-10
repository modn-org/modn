use super::{resolve_with_claims, resolve_with_permissions, InstallPlan, PlanIssue, PlanStatus};
use crate::manager_roots::ManagerRoots;
use crate::state::Store;
use std::path::Path;

mod fomod;
pub use fomod::{preview_fomod_install, FomodPreview};

/// Preview a ZIP installation against the active profile's file claims.
///
/// The returned plan lists every managed destination it would take from a
/// lower-priority package in `overrides`. Reading claims never writes.
pub fn preview_install_zip_with_claims(
    store: &Store,
    roots: &ManagerRoots,
    game_id: &str,
    game: &Path,
    archive: &Path,
    approved: &[String],
    appdata: Option<&Path>,
) -> anyhow::Result<InstallPlan> {
    preview_update_with_claims(
        store,
        roots,
        game_id,
        game,
        archive,
        approved,
        &[],
        None,
        appdata,
    )
}

/// Preview `archive` as an update against the active profile's file claims.
///
/// `replaced` names the game-relative files and exclusive folders of the
/// installed release, as [`preview_update_with_permissions`] does.
/// `replaced_package` names the package they belong to, so its own claims stay
/// owned by it and never appear as overrides.
#[expect(
    clippy::too_many_arguments,
    reason = "the store-aware update preview names the store and the replaced package beside the update inputs"
)]
pub fn preview_update_with_claims(
    store: &Store,
    roots: &ManagerRoots,
    game_id: &str,
    game: &Path,
    archive: &Path,
    approved: &[String],
    replaced: &[String],
    replaced_package: Option<&str>,
    appdata: Option<&Path>,
) -> anyhow::Result<InstallPlan> {
    let inspection = crate::archive::inspect(archive)?;
    let mut proposal = resolve_with_claims(
        store,
        roots,
        game_id,
        &inspection,
        game,
        approved,
        replaced,
        replaced_package,
        appdata,
    )?;
    if !inspection.format.is_installable() {
        proposal.status = PlanStatus::Blocked;
        proposal.blockers.push(PlanIssue {
            code: "NOT_INSTALLABLE".into(),
            message: "Only ZIP and 7z archives can be installed".into(),
            executable: None,
        });
    }
    Ok(proposal)
}

/// Produce a read-only ZIP installation preview through a selected game module.
/// A reviewable proposal is not an approval to write game files.
pub fn preview_install_zip(
    roots: &ManagerRoots,
    game_id: &str,
    game: &Path,
    archive: &Path,
) -> anyhow::Result<InstallPlan> {
    preview_install_zip_with_permissions(roots, game_id, game, archive, &[])
}

/// Preview with explicit, trusted per-destination tool-executable permissions.
pub fn preview_install_zip_with_permissions(
    roots: &ManagerRoots,
    game_id: &str,
    game: &Path,
    archive: &Path,
    approved: &[String],
) -> anyhow::Result<InstallPlan> {
    preview_update_with_permissions(roots, game_id, game, archive, approved, &[])
}

/// Preview a ZIP installation with an explicit appdata base for content roots.
pub fn preview_install_zip_with_appdata(
    roots: &ManagerRoots,
    game_id: &str,
    game: &Path,
    archive: &Path,
    appdata: &Path,
) -> anyhow::Result<InstallPlan> {
    preview_install_zip_with_appdata_permissions(roots, game_id, game, archive, &[], appdata)
}

/// Preview a ZIP installation with an explicit appdata base and trusted
/// per-destination tool-executable permissions.
pub fn preview_install_zip_with_appdata_permissions(
    roots: &ManagerRoots,
    game_id: &str,
    game: &Path,
    archive: &Path,
    approved: &[String],
    appdata: &Path,
) -> anyhow::Result<InstallPlan> {
    preview_update_with_appdata(roots, game_id, game, archive, approved, &[], appdata)
}

/// Preview `archive` as an update that replaces `replaced`: the game-relative
/// files and exclusive folders of the installed release. The game policy
/// plans as if those paths were already removed. Installation revalidates
/// the proposal against the real disk after it removes them.
pub fn preview_update_with_permissions(
    roots: &ManagerRoots,
    game_id: &str,
    game: &Path,
    archive: &Path,
    approved: &[String],
    replaced: &[String],
) -> anyhow::Result<InstallPlan> {
    preview_update_optional_appdata(roots, game_id, game, archive, approved, replaced, None)
}

/// Preview an update with an explicit appdata base for content roots.
pub fn preview_update_with_appdata(
    roots: &ManagerRoots,
    game_id: &str,
    game: &Path,
    archive: &Path,
    approved: &[String],
    replaced: &[String],
    appdata: &Path,
) -> anyhow::Result<InstallPlan> {
    preview_update_optional_appdata(
        roots,
        game_id,
        game,
        archive,
        approved,
        replaced,
        Some(appdata),
    )
}

pub(crate) fn preview_install_zip_optional_appdata(
    roots: &ManagerRoots,
    game_id: &str,
    game: &Path,
    archive: &Path,
    approved: &[String],
    replaced: &[String],
    appdata: Option<&Path>,
) -> anyhow::Result<InstallPlan> {
    preview_update_optional_appdata(roots, game_id, game, archive, approved, replaced, appdata)
}

fn preview_update_optional_appdata(
    roots: &ManagerRoots,
    game_id: &str,
    game: &Path,
    archive: &Path,
    approved: &[String],
    replaced: &[String],
    appdata: Option<&Path>,
) -> anyhow::Result<InstallPlan> {
    let inspection = crate::archive::inspect(archive)?;
    let mut proposal = resolve_with_permissions(
        roots,
        game_id,
        &inspection,
        game,
        approved,
        replaced,
        appdata,
    )?;
    if !inspection.format.is_installable() {
        proposal.status = PlanStatus::Blocked;
        proposal.blockers.push(PlanIssue {
            code: "NOT_INSTALLABLE".into(),
            message: "Only ZIP and 7z archives can be installed".into(),
            executable: None,
        });
    }
    Ok(proposal)
}
