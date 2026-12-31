use super::{ProviderInstaller, ProviderReview, ReplacedPackage, ResolvedPackage, ReviewedPackage};
use crate::archive::{code_files, CodeFiles};
use crate::catalog_pipeline::{preview_release, preview_update};
use crate::plan_document::ReviewIdentity;
use crate::planning::case_collision::block_across;
use crate::planning::{is_replaced, InstallPlan, PlanIssue, PlanStatus};
use crate::state::Store;
use crate::transactions::{ProviderNeed, ProviderProvenance};
use anyhow::Result;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const REVIEW_DOMAIN: &[u8] = b"modn-provider-review-v1\0";

#[derive(Serialize)]
struct ReviewFacts<'a> {
    origin: &'a ProviderProvenance,
    needs: &'a [ProviderNeed],
    #[serde(skip_serializing_if = "Option::is_none")]
    replaces: Option<&'a ReplacedPackage>,
    plan: &'a InstallPlan,
    code: &'a CodeFiles,
}

fn dropped(replaces: Option<&ReplacedPackage>, plan: &InstallPlan) -> Vec<String> {
    let old = replaces.map_or(&[][..], |old| &old.paths);
    old.iter()
        .filter(|path| {
            let path = std::slice::from_ref(*path);
            let mut files = plan.operations.iter();
            !files.any(|file| is_replaced(path, &file.destination))
        })
        .cloned()
        .collect()
}

fn block(plan: &mut InstallPlan, code: &str, message: String) {
    plan.blockers.push(PlanIssue {
        code: code.to_owned(),
        message,
        executable: None,
    });
    plan.status = PlanStatus::Blocked;
}

impl ProviderInstaller<'_> {
    pub(super) fn preview(
        &self,
        store: Option<&Store>,
        packages: impl Iterator<Item = (ResolvedPackage, PathBuf)>,
        approved: &[String],
    ) -> Result<ProviderReview> {
        let mut reviewed: Vec<ReviewedPackage> = Vec::new();
        let after = match store {
            Some(store) => store.planning_copy()?,
            None => Store::open_empty_in_memory(self.roots.profile())?,
        };
        let mut gone = Vec::new();
        for (mut resolved, archive) in packages {
            let replaces = resolved.replaces.as_ref();
            let mut plan = if let Some(before) = reviewed.last() {
                let ResolvedPackage {
                    install, replaces, ..
                } = &before.resolved;
                let old = replaces.as_ref().map(|old| old.id.as_str());
                after.record_planned(&before.plan, &install.origin.package, old)?;
                gone.extend(dropped(replaces.as_ref(), &before.plan));
                self.plan_after((&after, &gone), store, &resolved, &archive, approved)?
            } else {
                self.plan(store, replaces, &[], &archive, approved)?
            };
            if after.installed_archive(&plan.game_installation, &plan.archive_blake3)? {
                block(
                    &mut plan,
                    "ALREADY_INSTALLED",
                    "The same archive is installed already, or another mod of this change has it"
                        .to_owned(),
                );
            }
            let code = code_files(&archive, &plan)?;
            resolved.install.native_injector = !code.native.is_empty();
            let mut replaced_names = BTreeMap::new();
            for entry in &plan.overrides {
                if let Some(name) = after.package_name(&entry.replaced_package)? {
                    replaced_names.insert(entry.replaced_package.clone(), name);
                }
            }
            reviewed.push(ReviewedPackage {
                replaced_names,
                resolved,
                archive,
                plan,
                code,
            });
        }
        block_across(reviewed.iter_mut().map(|package| &mut package.plan));
        let facts: Vec<ReviewFacts<'_>> = reviewed
            .iter()
            .map(|package| ReviewFacts {
                origin: &package.resolved.install.origin,
                needs: &package.resolved.install.needs,
                replaces: package.resolved.replaces.as_ref(),
                plan: &package.plan,
                code: &package.code,
            })
            .collect();
        let identity = ReviewIdentity::of_value(REVIEW_DOMAIN, &facts)?;
        Ok(ProviderReview {
            packages: reviewed,
            identity,
        })
    }

    fn plan_after(
        &self,
        (after, gone): (&Store, &[String]),
        store: Option<&Store>,
        package: &ResolvedPackage,
        archive: &Path,
        approved: &[String],
    ) -> Result<InstallPlan> {
        let replaces = package.replaces.as_ref();
        let old = replaces.map(|old| old.id.as_str());
        self.plan(Some(after), replaces, gone, archive, approved)
            .and_then(|plan| after.fits_planned(&plan, old).map(|()| plan))
            .or_else(|error| {
                let mut plan = self.plan(store, replaces, &[], archive, approved)?;
                block(
                    &mut plan,
                    "NEEDED_MOD_CONFLICT",
                    format!(
                        "This mod cannot install after the other mods of this change: {error:#}"
                    ),
                );
                Ok(plan)
            })
    }

    pub(super) fn plan(
        &self,
        store: Option<&Store>,
        replaces: Option<&ReplacedPackage>,
        gone: &[String],
        archive: &Path,
        approved: &[String],
    ) -> Result<InstallPlan> {
        if replaces.is_some() || !gone.is_empty() {
            let old = match (store, replaces) {
                (Some(store), Some(old)) => {
                    store.installed_package(self.installation, &old.id)?.paths()
                }
                _ => Vec::new(),
            };
            return preview_update(
                store,
                self.roots,
                self.game_id,
                self.installation,
                archive,
                approved,
                &[&old, gone].concat(),
                replaces.map(|old| old.id.as_str()),
            );
        }
        preview_release(
            store,
            self.roots,
            self.game_id,
            self.installation,
            archive,
            approved,
        )
    }
}
