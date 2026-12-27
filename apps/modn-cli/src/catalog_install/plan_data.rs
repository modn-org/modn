use crate::dependency_plan;
use anyhow::{bail, Result};
use modn_core::acquisition::{ArchiveCache, CacheUse};
use modn_core::approval::Capabilities;
use modn_core::buckets::{BucketPackage, BucketSnapshot};
use modn_core::catalog_pipeline::{
    plan_install, CatalogPlan, ConsentInputs, InstallInput, InstallTarget, PlanRefusal,
};
use modn_core::state::Store;
use modn_core::transactions::{CatalogReference, DependencyState};
use std::path::{Path, PathBuf};

#[expect(
    clippy::too_many_arguments,
    reason = "the plan input keeps the selected release, catalog, state, target, supplied files, cache and consent explicit"
)]
pub(super) fn plan<'a>(
    selected: &'a BucketPackage,
    catalog: &'a BucketSnapshot,
    store: Option<&'a Store>,
    game_id: &'a str,
    installation: &'a Path,
    supplied: &'a [PathBuf],
    cache: &'a ArchiveCache,
    cache_use: CacheUse,
    flags: &Capabilities,
    companions: &'a [BucketPackage],
) -> Result<CatalogPlan> {
    plan_install(
        &InstallInput::new(
            selected,
            catalog,
            store,
            InstallTarget::new(game_id, installation),
            supplied,
            cache,
            cache_use,
            ConsentInputs::new(flags.clone()),
        )
        .with_companions(companions),
    )
}

pub(super) fn archive_refusals(
    plan: &CatalogPlan,
    selected: &CatalogReference,
    reference: &str,
    dry_run: bool,
) -> Result<()> {
    for refusal in &plan.refusals {
        match refusal {
            PlanRefusal::ArchiveUnmatched { path } => {
                bail!(
                    "{}: archive BLAKE3 does not match catalog manifest of {reference} or its dependencies",
                    path.display()
                );
            }
            PlanRefusal::ArchiveRequired {
                reference: release,
                source,
            } if release == selected && !dry_run => {
                bail!(
                    "{reference}: {}, then use modn install {reference} --file <archive>",
                    dependency_plan::acquisition(source)
                );
            }
            _ => {}
        }
    }
    Ok(())
}

pub(super) fn installing(plan: &CatalogPlan) -> Vec<&BucketPackage> {
    plan.order
        .iter()
        .filter(|release| {
            release
                .state
                .as_ref()
                .is_none_or(|state| matches!(state, DependencyState::Missing))
        })
        .map(|release| &release.package)
        .collect()
}
