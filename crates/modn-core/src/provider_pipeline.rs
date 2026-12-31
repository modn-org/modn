//! Install a package of an online provider with everything it needs.
//!
//! [`ProviderInstaller::resolve`] reads the packages, [`ProviderInstaller::review`]
//! downloads and previews their archives, and [`ProviderInstaller::install`]
//! commits the reviewed packages as one operation.
//! [`ProviderInstaller::resolve_update`] and [`ProviderInstaller::update`] do
//! the same for another version of an installed package. No bucket maintainer
//! reviewed them, and the provider publishes no digest, so a front end must
//! show [`ProviderReview`] before it installs.

use crate::acquisition::{ArchiveCache, ArchiveDigest};
use crate::archive::{code_files, CodeFiles};
use crate::catalog_pipeline::{preview_release, preview_update};
use crate::error::{coded, ErrorCode};
use crate::manager_roots::ManagerRoots;
use crate::plan_document::ReviewIdentity;
use crate::planning::case_collision::block_across;
use crate::planning::{InstallPlan, PlanStatus};
use crate::providers::{
    ProviderClient, ProviderDependency, ProviderPackage, ProviderPackageVersion, ProviderRelease,
};
use crate::state::Store;
use crate::transactions::{
    CatalogReference, ManagedPackage, NativeInjectorPolicy, ProviderInstall, ProviderMember,
    ProviderNeed, ProviderNeedState, ProviderProvenance,
};
use anyhow::Result;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[cfg(test)]
mod tests;
mod update;

pub use update::{ProviderChange, ReplacedPackage};

const REVIEW_DOMAIN: &[u8] = b"modn-provider-review-v1\0";

/// Where and from what an install of provider packages runs.
#[expect(
    clippy::exhaustive_structs,
    reason = "a front end builds this from its selection"
)]
pub struct ProviderInstaller<'a> {
    /// The manager-owned locations for the module registry.
    pub roots: &'a ManagerRoots,
    /// Registered game ID.
    pub game_id: &'a str,
    /// Canonical installation root.
    pub installation: &'a Path,
    /// The game's community on the provider.
    pub community: &'a str,
    /// Client of the provider.
    pub client: &'a ProviderClient<'a>,
    /// The provider packages that buckets carry, with every bucket mod that
    /// carries one. A bucket mod wins over the provider.
    pub carried: BTreeMap<ProviderPackage, Vec<CatalogReference>>,
}

/// One package that an install adds.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ResolvedPackage {
    /// Its release on the provider.
    pub release: ProviderRelease,
    /// What the install records about it, before its files are known.
    pub install: ProviderInstall,
    /// The archive digest that Modn recorded for this version before. Without
    /// one, nothing vouches for the bytes of the first download.
    pub pin: Option<ArchiveDigest>,
    /// The installed version that this one replaces, in an update.
    pub replaces: Option<ReplacedPackage>,
}

/// One package with its verified archive and planned files.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ReviewedPackage {
    /// The resolved package. It records whether the package has native code.
    pub resolved: ResolvedPackage,
    /// Archive in the cache.
    pub archive: PathBuf,
    /// The proposal of the game module.
    pub plan: InstallPlan,
    /// The planned files that hold program code.
    pub code: CodeFiles,
}

impl ReviewedPackage {
    /// Whether the game module allows this package as previewed.
    #[must_use]
    pub fn reviewable(&self) -> bool {
        self.plan.status == PlanStatus::Reviewable && self.plan.blockers.is_empty()
    }

    fn member(&self, approved: &[String]) -> ProviderMember {
        ProviderMember::new(
            self.archive.clone(),
            self.resolved.install.clone(),
            approved.to_vec(),
        )
    }
}

/// Everything that one install would do, needed packages first.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ProviderReview {
    /// The packages in install order. The selected one is last.
    pub packages: Vec<ReviewedPackage>,
    /// Identity of the packages, digests, files and code of this review.
    pub identity: ReviewIdentity,
}

impl ProviderInstaller<'_> {
    /// Resolve `package` and the packages it needs, needed packages first.
    ///
    /// Without `version`, the newest version counts. A package that the game
    /// has, from the provider or from a bucket, is not part of the answer.
    ///
    /// # Errors
    ///
    /// Returns `ALREADY_INSTALLED` for an installed package, `DEPENDENCY_MISSING`
    /// when an installed package is too old or damaged or when a bucket carries
    /// a needed package, `INVALID_ARGUMENTS` when a bucket carries `package`,
    /// and the errors of [`ProviderClient::tree`].
    pub fn resolve(
        &self,
        store: Option<&Store>,
        package: &ProviderPackage,
        version: Option<&ProviderPackageVersion>,
    ) -> Result<Vec<ResolvedPackage>> {
        if let Some(reference) = self.carrier(package) {
            return Err(coded(
                ErrorCode::InvalidArguments,
                format!(
                    "the bucket {} has {package} as {}; install it with 'modn install {reference}'",
                    reference.bucket, reference.mod_id
                ),
            ));
        }
        let version = match version {
            Some(version) => version.clone(),
            None => self.newest(package)?.0,
        };
        let root = ProviderDependency::new(package.clone(), version);
        if !matches!(self.state(store, &root)?, ProviderNeedState::Missing) {
            return Err(coded(
                ErrorCode::AlreadyInstalled,
                format!("{package} is already installed"),
            ));
        }
        let tree = self
            .client
            .tree(self.community, &root, &|need| self.installed(store, need))?;
        tree.into_iter()
            .map(|release| self.resolved(store, release))
            .collect()
    }

    /// Get the archives of `packages` and preview their files.
    ///
    /// `approved` names the tool executables that the user approved.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`ProviderClient::download`] and of the game
    /// module, and `ARCHIVE_INVALID` for an archive that is not a ZIP file.
    pub fn review(
        &self,
        store: Option<&Store>,
        cache: &ArchiveCache,
        packages: Vec<ResolvedPackage>,
        approved: &[String],
    ) -> Result<ProviderReview> {
        let mut archives = Vec::new();
        for package in &packages {
            let archive = self
                .client
                .download(cache, &package.release, package.pin.as_ref())?;
            archives.push(archive.path);
        }
        self.preview(store, packages.into_iter().zip(archives), approved)
    }

    /// Install the packages of `review` in order, as one operation.
    ///
    /// The game module plans every package again under the transaction lock,
    /// and any other answer than the reviewed one stops the install before a
    /// file changes. It plans a package once more just before its turn. When
    /// the files of the earlier packages change that plan, this call removes
    /// them again. The caller sets the history context of `store` first.
    ///
    /// # Errors
    ///
    /// Returns `PLAN_BLOCKED` for a blocked package, `PLAN_STALE` when the
    /// review no longer holds, and the errors of
    /// [`Store::install_provider_stack`].
    pub fn install(
        &self,
        store: &mut Store,
        review: &ProviderReview,
        approved: &[String],
        policy: NativeInjectorPolicy,
    ) -> Result<Vec<ManagedPackage>> {
        for package in &review.packages {
            ensure_reviewable(package.resolved.release.package.as_str(), &package.plan)?;
        }
        let members: Vec<ProviderMember> = review
            .packages
            .iter()
            .map(|package| package.member(approved))
            .collect();
        let mut turn = 0;
        store.install_provider_stack(self.installation, &members, policy, |store, _| {
            turn += 1;
            self.turn(store, review, turn - 1, approved)
        })
    }

    fn turn(
        &self,
        store: &Store,
        review: &ProviderReview,
        index: usize,
        approved: &[String],
    ) -> Result<InstallPlan> {
        if index == 0 {
            let again = review.packages.iter().map(|package| {
                let mut resolved = package.resolved.clone();
                resolved.install.native_injector = false;
                (resolved, package.archive.clone())
            });
            let again = self.preview(Some(store), again, approved)?;
            if again.identity != review.identity {
                return Err(stale("the installation plan"));
            }
        }
        let ReviewedPackage {
            resolved,
            archive,
            plan: reviewed,
            ..
        } = &review.packages[index];
        let plan = self.plan(Some(store), resolved.replaces.as_ref(), archive, approved)?;
        ensure_reviewable(&resolved.install.origin.package, &plan)?;
        if !same_files(reviewed, &plan) {
            return Err(stale("the file list of this package"));
        }
        Ok(plan)
    }

    fn newest(
        &self,
        package: &ProviderPackage,
    ) -> Result<(ProviderPackageVersion, Option<Duration>)> {
        let page = self.client.package(self.community, package)?;
        let version = page.value.entry.version.ok_or_else(|| {
            coded(
                ErrorCode::ModNotFound,
                format!("{package} has no version to install"),
            )
        })?;
        Ok((version, page.stale))
    }

    fn preview(
        &self,
        store: Option<&Store>,
        packages: impl Iterator<Item = (ResolvedPackage, PathBuf)>,
        approved: &[String],
    ) -> Result<ProviderReview> {
        let mut reviewed = Vec::new();
        for (mut resolved, archive) in packages {
            let plan = self.plan(store, resolved.replaces.as_ref(), &archive, approved)?;
            let code = code_files(&archive, &plan)?;
            resolved.install.native_injector = !code.native.is_empty();
            reviewed.push(ReviewedPackage {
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

    fn plan(
        &self,
        store: Option<&Store>,
        replaces: Option<&ReplacedPackage>,
        archive: &Path,
        approved: &[String],
    ) -> Result<InstallPlan> {
        if let Some(old) = replaces {
            return preview_update(
                store,
                self.roots,
                self.game_id,
                self.installation,
                archive,
                approved,
                &old.paths,
                Some(&old.id),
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

    fn resolved(&self, store: Option<&Store>, release: ProviderRelease) -> Result<ResolvedPackage> {
        let origin = ProviderProvenance::new(
            self.client.provider_id(),
            &release.package,
            &release.version,
        )?;
        let pin = match store {
            Some(store) => store.provider_archive_pin(&origin)?,
            None => None,
        };
        let needs = release
            .dependencies
            .iter()
            .map(|need| self.need(store, need))
            .collect::<Result<_>>()?;
        Ok(ResolvedPackage {
            install: ProviderInstall::new(origin, release.download_url.clone(), needs),
            pin: pin.map(|pin| ArchiveDigest::new(&pin)).transpose()?,
            replaces: None,
            release,
        })
    }

    fn carrier(&self, package: &ProviderPackage) -> Option<&CatalogReference> {
        self.carried.get(package)?.first()
    }

    fn need(&self, store: Option<&Store>, need: &ProviderDependency) -> Result<ProviderNeed> {
        let mut catalog = self.carrier(&need.package);
        if let (Some(store), Some(references)) = (store, self.carried.get(&need.package)) {
            let installed = store.installed(self.installation)?;
            let managed = |reference: &&CatalogReference| {
                installed
                    .iter()
                    .any(|package| package.catalog.as_ref() == Some(*reference))
            };
            catalog = references.iter().find(managed).or(catalog);
        }
        Ok(ProviderNeed::new(
            &need.package,
            &need.version,
            catalog.cloned(),
        ))
    }

    fn state(&self, store: Option<&Store>, need: &ProviderDependency) -> Result<ProviderNeedState> {
        let Some(store) = store else {
            return Ok(ProviderNeedState::Missing);
        };
        store.provider_need_state(
            self.installation,
            self.client.provider_id(),
            &self.need(Some(store), need)?,
        )
    }

    fn installed(&self, store: Option<&Store>, need: &ProviderDependency) -> Result<bool> {
        let (package, version) = (&need.package, &need.version);
        let problem = match self.state(store, need)? {
            ProviderNeedState::Ready(_) => return Ok(true),
            ProviderNeedState::Damaged(id) => {
                format!("{package} is installed, but its files are missing or changed; repair {id} first")
            }
            ProviderNeedState::Older(found) => format!(
                "{package} {version} or later is needed, and {found} is installed; update it first"
            ),
            ProviderNeedState::Missing => match self.carrier(package) {
                None => return Ok(false),
                Some(reference) => format!(
                    "{package} is needed, and the bucket {} has it as {}; run 'modn install {reference}' first",
                    reference.bucket, reference.mod_id
                ),
            },
        };
        Err(coded(ErrorCode::DependencyMissing, problem))
    }
}

#[derive(Serialize)]
struct ReviewFacts<'a> {
    origin: &'a ProviderProvenance,
    needs: &'a [ProviderNeed],
    #[serde(skip_serializing_if = "Option::is_none")]
    replaces: Option<&'a ReplacedPackage>,
    plan: &'a InstallPlan,
    code: &'a CodeFiles,
}

fn same_files(reviewed: &InstallPlan, plan: &InstallPlan) -> bool {
    let files = |plan: &InstallPlan| -> BTreeSet<([String; 3], Option<String>)> {
        let files = plan.operations.iter();
        files
            .map(|file| {
                let names = [&file.root, &file.source, &file.destination];
                (names.map(ToString::to_string), file.owned_directory.clone())
            })
            .collect()
    };
    reviewed.archive_blake3 == plan.archive_blake3 && files(reviewed) == files(plan)
}

fn stale(what: &str) -> anyhow::Error {
    coded(
        ErrorCode::PlanStale,
        format!("{what} changed since review; review it again"),
    )
}

fn ensure_reviewable(package: &str, plan: &InstallPlan) -> Result<()> {
    if plan.status == PlanStatus::Reviewable && plan.blockers.is_empty() {
        return Ok(());
    }
    Err(coded(
        ErrorCode::PlanBlocked,
        format!("{package}: installation blocked{}", plan.blocker_details()),
    ))
}
