use super::archives::ResolvedArchives;
use super::order::OrderedRelease;
use super::plan::PlanConflict;
use crate::state::Store;
use anyhow::Result;
use std::path::Path;

pub(super) fn resolve(
    order: &[OrderedRelease],
    archives: &ResolvedArchives,
    installing: &[usize],
    store: Option<&Store>,
    installation: &Path,
) -> Result<Vec<PlanConflict>> {
    let Some(store) = store else {
        return Ok(Vec::new());
    };
    let mut conflicts = Vec::new();
    for &index in installing {
        let installed = store.conflicting_packages_for_digest(
            installation,
            Some(&order[index].release),
            &archives.releases[index].digest,
        )?;
        if !installed.is_empty() {
            conflicts.push(PlanConflict {
                reference: order[index].package.reference(),
                installed,
            });
        }
    }
    Ok(conflicts)
}
