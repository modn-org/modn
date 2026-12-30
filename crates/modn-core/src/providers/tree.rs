use super::{ProviderClient, ProviderDependency, ProviderPackage, ProviderRelease};
use crate::error::{code_of, coded, ErrorCode};
use anyhow::Result;
use std::collections::{BTreeMap, BTreeSet};

/// The most releases that Modn reads to resolve one install.
pub const TREE_LIMIT: usize = 100;

type Chosen = BTreeMap<ProviderPackage, ProviderRelease>;

impl ProviderClient<'_> {
    /// Resolve `root` and everything it needs, needed packages first.
    ///
    /// Each package appears once, with the highest version that a package of
    /// the tree names. `installed` answers whether the game already has a
    /// dependency; its refusal stops the resolution. Modn does not read the
    /// needs of an installed package.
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
        let first = self.release(community, &root.package, &root.version)?;
        let mut read = 1;
        let mut chosen = Chosen::from([(root.package.clone(), first)]);
        loop {
            let mut raised = false;
            let mut seen = BTreeSet::new();
            let mut open = vec![root.package.clone()];
            while let Some(package) = open.pop() {
                if !seen.insert(package.clone()) {
                    continue;
                }
                for need in chosen[&package].dependencies.clone() {
                    let found = chosen.get(&need.package);
                    let newer = match found {
                        Some(found) => found.version.is_older_than(&need.version)?,
                        None if installed(&need)? => continue,
                        None => true,
                    };
                    if newer && need.package != root.package {
                        raised |= found.is_some();
                        read += 1;
                        if read > TREE_LIMIT {
                            return Err(self.refuse(&format!(
                                "{} needs more than {TREE_LIMIT} packages",
                                root.package
                            )));
                        }
                        let release = self.needed(community, &package, &need)?;
                        chosen.insert(need.package.clone(), release);
                    }
                    open.push(need.package);
                }
            }
            if !raised {
                chosen.retain(|package, _| seen.contains(package));
                return self.ordered(chosen, &root.package);
            }
        }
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
