use super::{ensure_reviewable, ProviderInstaller, ProviderReview, ResolvedPackage};
use crate::error::{coded, ErrorCode};
use crate::providers::{ProviderDependency, ProviderPackage, ProviderPackageVersion};
use crate::state::Store;
use crate::transactions::{ManagedPackage, NativeInjectorPolicy, ProviderNeedState};
use anyhow::{Error, Result};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// The installed version that an update replaces.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct ReplacedPackage {
    /// Managed package ID.
    pub id: String,
    /// Its version on the provider.
    pub version: String,
    /// The files and exclusive folders that the package owns.
    pub paths: Vec<String>,
}

/// One package that an update installed, with its own history record.
#[derive(Debug, Serialize)]
#[non_exhaustive]
pub struct ProviderChange {
    /// The new managed package.
    pub package: ManagedPackage,
    /// The version that it replaced, or `None` for a package that was missing.
    pub replaced_version: Option<String>,
    /// The operation that `modn undo` reverses.
    pub operation_id: Option<String>,
}

impl ProviderInstaller<'_> {
    /// Resolve another version of the installed `package`, with every needed
    /// package that is missing or too old, needed packages first.
    ///
    /// Without `version`, the newest version counts. The answer is empty when
    /// the installed version is current. Only a named `version` can be lower
    /// than the installed one.
    ///
    /// # Errors
    ///
    /// Returns `PACKAGE_NOT_FOUND` when `package` was not installed from the
    /// provider, `PACKAGE_PINNED` for a pinned package that has to change,
    /// an [`UnreadyNeed`](super::UnreadyNeed) for a damaged package that has to
    /// change and for a needed package that belongs to a bucket, `PLAN_BLOCKED`
    /// when another online mod needs a higher version or for a dependency cycle,
    /// `PROVIDER_UNAVAILABLE` when only an expired answer says that the
    /// installed version is current, and the errors of
    /// [`ProviderClient::tree`](crate::providers::ProviderClient::tree).
    pub fn resolve_update(
        &self,
        store: &Store,
        package: &ProviderPackage,
        version: Option<&ProviderPackageVersion>,
    ) -> Result<Vec<ResolvedPackage>> {
        let old = self.managed(store, package)?.ok_or_else(|| {
            coded(
                ErrorCode::PackageNotFound,
                format!(
                    "{package} is not installed from {}",
                    self.client.provider_name()
                ),
            )
        })?;
        old.ensure_unpinned()?;
        let installed = ProviderPackageVersion::new(&provider_version(&old))?;
        let (target, stale) = match version {
            Some(version) => (version.clone(), None),
            None => self.newest(package)?,
        };
        if target == installed || (version.is_none() && !installed.is_older_than(&target)?) {
            if stale.is_some() {
                return Err(coded(
                    ErrorCode::ProviderUnavailable,
                    format!(
                        "{} does not answer, and its last answer names no newer version of {package}; try again later",
                        self.client.provider_name()
                    ),
                ));
            }
            return Ok(Vec::new());
        }
        self.installed(
            Some(store),
            &ProviderDependency::new(package.clone(), installed),
        )?;
        let root = ProviderDependency::new(package.clone(), target);
        let tree = self
            .client
            .tree(self.community, &root, &|need| self.kept(store, need))?;
        let packages: Vec<ResolvedPackage> = tree
            .into_iter()
            .map(|release| {
                let replaced = self.managed(store, &release.package)?;
                let mut resolved = self.resolved(Some(store), release)?;
                resolved.replaces = replaced.as_ref().map(ReplacedPackage::of);
                Ok(resolved)
            })
            .collect::<Result<_>>()?;
        if let Some(selected) = packages.last() {
            store.ensure_provider_dependents_accept(self.installation, &old, &selected.install)?;
        }
        self.ensure_no_cycle(store, &packages)?;
        Ok(packages)
    }

    fn ensure_no_cycle(&self, store: &Store, packages: &[ResolvedPackage]) -> Result<()> {
        let mut reached: BTreeMap<&ProviderPackage, BTreeSet<String>> = BTreeMap::new();
        for package in packages {
            let mut needs = BTreeSet::new();
            for need in &package.release.dependencies {
                if let Some(found) = reached.get(&need.package) {
                    needs.extend(found.iter().cloned());
                } else if let ProviderNeedState::Ready(id) = self.state(Some(store), need)? {
                    needs.insert(id);
                }
            }
            let name = &package.release.package;
            if let Some(old) = &package.replaces {
                store.ensure_no_cycle(name.as_str(), &old.id, needs.iter().cloned().collect())?;
            }
            reached.insert(name, needs);
        }
        Ok(())
    }

    /// Apply `review` of a [`resolve_update`](Self::resolve_update) answer.
    ///
    /// Each package is its own operation with its own undo, needed packages
    /// first. The game module plans every package again under the first
    /// transaction lock, and any other answer than the reviewed one stops the
    /// update before a file changes. When a later package fails, the earlier
    /// ones stay. They still satisfy the version that stays installed, and the
    /// error names them.
    ///
    /// # Errors
    ///
    /// Returns `PLAN_BLOCKED` for a blocked package, `PLAN_STALE` when the
    /// review no longer holds, and the errors of
    /// [`Store::update_provider_package`] and
    /// [`Store::install_provider_stack`].
    pub fn update(
        &self,
        store: &mut Store,
        review: &ProviderReview,
        approved: &[String],
        policy: NativeInjectorPolicy,
    ) -> Result<Vec<ProviderChange>> {
        for package in &review.packages {
            let install = &package.resolved.install;
            ensure_reviewable(&install.origin.package, &package.plan)?;
            install.ensure_native_injector_allowed(policy)?;
        }
        let mut changes: Vec<ProviderChange> = Vec::new();
        for (index, reviewed) in review.packages.iter().enumerate() {
            let member = reviewed.member(approved);
            let replaced = reviewed.resolved.replaces.as_ref();
            let result = match replaced {
                Some(old) => store.update_provider_package(
                    self.installation,
                    &old.id,
                    &member,
                    policy,
                    None,
                    |store| self.turn(store, review, index, approved),
                ),
                None => store
                    .install_provider_stack(
                        self.installation,
                        std::slice::from_ref(&member),
                        policy,
                        |store, _| self.turn(store, review, index, approved),
                    )
                    .map(|mut installed| installed.remove(0)),
            };
            let package = match result {
                Ok(package) => package,
                Err(error) => return Err(after(&changes, error)),
            };
            changes.push(ProviderChange {
                package,
                replaced_version: replaced.map(|old| old.version.clone()),
                operation_id: store.committed_operation_id().map(str::to_owned),
            });
        }
        Ok(changes)
    }

    fn managed(&self, store: &Store, package: &ProviderPackage) -> Result<Option<ManagedPackage>> {
        let mut installed = store.installed(self.installation)?.into_iter();
        Ok(installed.find(|managed| {
            managed.provider.as_ref().is_some_and(|origin| {
                origin.provider == self.client.provider_id() && origin.package == package.as_str()
            })
        }))
    }

    fn kept(&self, store: &Store, need: &ProviderDependency) -> Result<bool> {
        if let ProviderNeedState::Older { .. } = self.state(Some(store), need)? {
            if let Some(old) = self.managed(store, &need.package)? {
                old.ensure_unpinned()?;
                return Ok(false);
            }
        }
        self.installed(Some(store), need)
    }
}

impl ReplacedPackage {
    fn of(package: &ManagedPackage) -> Self {
        Self {
            id: package.id.clone(),
            version: provider_version(package),
            paths: package.paths(),
        }
    }
}

fn provider_version(package: &ManagedPackage) -> String {
    let origin = package.provider.as_ref();
    origin.map_or_else(String::new, |origin| origin.version.clone())
}

fn after(changes: &[ProviderChange], error: Error) -> Error {
    let names: Vec<&str> = changes
        .iter()
        .filter_map(|change| change.package.provider.as_ref())
        .map(|origin| origin.package.as_str())
        .collect();
    if names.is_empty() {
        return error;
    }
    error.context(format!("the update stopped after {}", names.join(", ")))
}
