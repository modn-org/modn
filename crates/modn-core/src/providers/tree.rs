use super::{
    ProviderClient, ProviderDependency, ProviderPackage, ProviderPackageVersion, ProviderRelease,
};
use crate::error::{code_of, coded, ErrorCode};
use anyhow::Result;
use std::collections::{BTreeMap, HashMap};

/// The most releases that Modn reads to resolve one install.
pub const TREE_LIMIT: usize = 100;

type Chosen = BTreeMap<ProviderPackage, ProviderRelease>;
type Highest = BTreeMap<ProviderPackage, ProviderPackageVersion>;
type Read = HashMap<ProviderDependency, Result<ProviderRelease>>;

impl ProviderClient<'_> {
    /// Resolve `root` and everything it needs, needed packages first.
    ///
    /// Each package appears once. Its version is the highest one that a
    /// release names, also a release that a newer one then replaces. So the
    /// answer does not depend on the order of the names. `installed` answers
    /// whether the game already has a dependency; its refusal stops the
    /// resolution. Modn does not read the needs of an installed package.
    ///
    /// # Errors
    ///
    /// Returns `DEPENDENCY_MISSING` when the provider has no such package,
    /// `PROVIDER_ANSWER_INVALID` for a cycle, for a version that cannot be
    /// compared and for a tree of more than [`TREE_LIMIT`] releases, and the
    /// errors of [`release`](Self::release).
    pub fn tree(
        &self,
        community: &str,
        root: &ProviderDependency,
        installed: &dyn Fn(&ProviderDependency) -> Result<bool>,
    ) -> Result<Vec<ProviderRelease>> {
        let (mut read, highest) = self.read_all(community, root, installed)?;
        let mut chosen = Chosen::new();
        let mut open = vec![root.clone()];
        while let Some(next) = open.pop() {
            let Some(release) = read.remove(&next) else {
                continue;
            };
            let release = release?;
            for need in &release.dependencies {
                if need.package != root.package && installed(need)? {
                    continue;
                }
                let version = highest.get(&need.package).unwrap_or(&need.version);
                open.push(ProviderDependency::new(
                    need.package.clone(),
                    version.clone(),
                ));
            }
            chosen.insert(next.package, release);
        }
        self.ordered(chosen, &root.package)
    }

    fn read_all(
        &self,
        community: &str,
        root: &ProviderDependency,
        installed: &dyn Fn(&ProviderDependency) -> Result<bool>,
    ) -> Result<(Read, Highest)> {
        let first = self.release(community, &root.package, &root.version)?;
        let mut highest = Highest::from([(root.package.clone(), root.version.clone())]);
        let mut open = vec![first.clone()];
        let mut read = Read::from([(root.clone(), Ok(first))]);
        while let Some(dependent) = open.pop() {
            for need in &dependent.dependencies {
                let known = need.package == root.package || read.contains_key(need);
                if known || !matches!(installed(need), Ok(false)) {
                    continue;
                }
                if read.len() == TREE_LIMIT {
                    return Err(self.refuse(&format!(
                        "{} needs more than {TREE_LIMIT} packages",
                        root.package
                    )));
                }
                let release = self.needed(community, &dependent.package, need);
                let release = match release {
                    Err(error) if code_of(&error) != Some(ErrorCode::DependencyMissing) => {
                        return Err(error);
                    }
                    release => release,
                };
                open.extend(release.as_ref().ok().cloned());
                let raised = match highest.get(&need.package) {
                    Some(found) => found.is_older_than(&need.version)?,
                    None => true,
                };
                if raised {
                    highest.insert(need.package.clone(), need.version.clone());
                }
                read.insert(need.clone(), release);
            }
        }
        Ok((read, highest))
    }

    fn needed(
        &self,
        community: &str,
        dependent: &ProviderPackage,
        need: &ProviderDependency,
    ) -> Result<ProviderRelease> {
        self.release(community, &need.package, &need.version)
            .map_err(|error| {
                if code_of(&error) != Some(ErrorCode::ModNotFound) {
                    return error;
                }
                coded(
                    ErrorCode::DependencyMissing,
                    format!(
                        "{dependent} needs {} {}: {error:#}",
                        need.package, need.version
                    ),
                )
            })
    }

    fn ordered(&self, mut chosen: Chosen, root: &ProviderPackage) -> Result<Vec<ProviderRelease>> {
        let mut order = Vec::new();
        let mut path = vec![root.clone()];
        while let Some(package) = path.last() {
            let next = chosen.get(package).and_then(|release| {
                let needs = release.dependencies.iter().map(|need| &need.package);
                needs.into_iter().find(|need| chosen.contains_key(*need))
            });
            let Some(next) = next.cloned() else {
                order.extend(chosen.remove(package));
                path.pop();
                continue;
            };
            if let Some(start) = path.iter().position(|package| *package == next) {
                let mut names: Vec<&str> =
                    path[start..].iter().map(ProviderPackage::as_str).collect();
                names.push(next.as_str());
                return Err(self.refuse(&format!(
                    "these packages need each other: {}",
                    names.join(" needs ")
                )));
            }
            path.push(next);
        }
        Ok(order)
    }

    fn refuse(&self, detail: &str) -> anyhow::Error {
        super::invalid_answer(self.provider.name(), detail)
    }
}
