use super::journal::{lock_store, ManagedPackage};
use super::CatalogReference;
use crate::error::{coded, ErrorCode};
use crate::state::Store;
use anyhow::{bail, Context, Result};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Which related packages leave together with the selected package.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct UninstallScope {
    /// Also remove each dependency that no remaining package needs.
    pub dependencies: bool,
    /// Also remove every package that needs the selected package.
    pub dependents: bool,
}

impl UninstallScope {
    /// Also remove each dependency that no remaining package needs, when `include` is set.
    #[must_use]
    pub fn including_dependencies(mut self, include: bool) -> Self {
        self.dependencies = include;
        self
    }

    /// Also remove every package that needs the selection, when `include` is set.
    #[must_use]
    pub fn including_dependents(mut self, include: bool) -> Self {
        self.dependents = include;
        self
    }
}

/// One package an uninstall removes.
#[expect(missing_docs, reason = "Field and variant names state their meaning")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct PlannedRemoval {
    pub id: String,
    /// Catalog identity, when the package was installed from a bucket.
    pub catalog: Option<CatalogReference>,
    pub files: usize,
    /// Shared files that the next claimant takes over instead of removal.
    pub restores: Vec<PlannedRestore>,
}

/// One shared file that survives a removal with another package's bytes.
#[expect(missing_docs, reason = "Field names state their meaning")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct PlannedRestore {
    pub destination: String,
    pub package_id: String,
}

struct Links {
    needs: BTreeMap<String, BTreeSet<String>>,
    needed_by: BTreeMap<String, BTreeSet<String>>,
}

impl Links {
    fn load(store: &Store, packages: &[ManagedPackage]) -> Result<Self> {
        let known: BTreeSet<&str> = packages.iter().map(|p| p.id.as_str()).collect();
        let mut links = Self {
            needs: BTreeMap::new(),
            needed_by: BTreeMap::new(),
        };
        if !store.has_table("package_dependencies")? {
            return Ok(links);
        }
        let mut statement = store
            .connection
            .prepare("SELECT package_id, dependency_id FROM package_dependencies")?;
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (package, dependency) in rows {
            if known.contains(package.as_str()) && known.contains(dependency.as_str()) {
                links
                    .needs
                    .entry(package.clone())
                    .or_default()
                    .insert(dependency.clone());
                links
                    .needed_by
                    .entry(dependency)
                    .or_default()
                    .insert(package);
            }
        }
        Ok(links)
    }

    fn needing(&self, id: &str) -> impl Iterator<Item = &String> {
        self.needed_by.get(id).into_iter().flatten()
    }

    fn needed(&self, id: &str) -> impl Iterator<Item = &String> {
        self.needs.get(id).into_iter().flatten()
    }
}

impl Store {
    /// Set a managed package's pin under the transaction lock. Return its ID and whether it changed.
    pub fn set_package_pin(
        &mut self,
        game: &Path,
        selector: &str,
        pinned: bool,
    ) -> Result<(String, bool)> {
        let _guard = lock_store(self)?;
        self.ensure_idle()?;
        let packages = self.installed(game)?;
        let id = resolve(&packages, selector)?;
        let changed = self.connection.execute(
            "UPDATE managed_packages SET pinned=?1 WHERE id=?2 AND pinned<>?1",
            rusqlite::params![pinned, id],
        )? != 0;
        Ok((id, changed))
    }

    /// Plan an uninstall without changing anything.
    ///
    /// The plan lists packages in removal order. It fails when `selector`
    /// matches no package or several, or when other packages need the
    /// selection and `scope` does not include them.
    pub fn plan_uninstall(
        &self,
        game: &Path,
        selector: &str,
        scope: UninstallScope,
    ) -> Result<Vec<PlannedRemoval>> {
        let packages = self.installed(game)?;
        let links = Links::load(self, &packages)?;
        let target = resolve(&packages, selector)?;
        let label = |id: &str| -> String {
            packages
                .iter()
                .find(|p| p.id == id)
                .and_then(|p| {
                    let provided = || p.provider.as_ref().map(|origin| origin.package.clone());
                    p.catalog
                        .as_ref()
                        .map(ToString::to_string)
                        .or_else(provided)
                })
                .map_or_else(|| id.to_owned(), |name| format!("{id} ({name})"))
        };

        let mut removal = BTreeSet::from([target.clone()]);
        let mut queue = vec![target.clone()];
        while let Some(id) = queue.pop() {
            for dependent in links.needing(&id) {
                if removal.insert(dependent.clone()) {
                    queue.push(dependent.clone());
                }
            }
        }
        if removal.len() > 1 && !scope.dependents {
            let others: Vec<String> = removal
                .iter()
                .filter(|id| **id != target)
                .map(|id| label(id))
                .collect();
            return Err(coded(
                ErrorCode::PackageNeeded,
                format!(
                    "managed package {target} is required by {}; uninstall dependents first or remove them together",
                    others.join(", ")
                ),
            ));
        }

        if scope.dependencies {
            let mut changed = true;
            while changed {
                changed = false;
                let members: Vec<String> = removal.iter().cloned().collect();
                for member in members {
                    for dependency in links.needed(&member) {
                        let free = links.needing(dependency).all(|d| removal.contains(d));
                        if free && removal.insert(dependency.clone()) {
                            changed = true;
                        }
                    }
                }
            }
        }

        let mut order = Vec::new();
        while !removal.is_empty() {
            let next = packages
                .iter()
                .rev()
                .map(|p| &p.id)
                .find(|id| removal.contains(*id) && links.needing(id).all(|d| !removal.contains(d)))
                .context("dependency cycle among managed packages")?
                .clone();
            removal.remove(&next);
            order.push(next);
        }
        let mut planned = Vec::new();
        let mut removing = BTreeSet::new();
        for id in order {
            let package = packages
                .iter()
                .find(|p| p.id == id)
                .context("removal plan names an unknown package")?;
            removing.insert(package.id.clone());
            let mut restores = Vec::new();
            for file in &package.files {
                let journal_file = super::journal::JournalFile {
                    ordinal: restores.len(),
                    root: super::journal::parse_root_kind(&file.root)?,
                    destination: file.destination.clone(),
                    archive_entry: String::new(),
                    blake3: file.blake3.clone(),
                    bytes: file.bytes,
                };
                if let Some(candidate) =
                    super::restore::next_claim(self, game, &journal_file, &removing)?
                {
                    restores.push(PlannedRestore {
                        destination: file.destination.clone(),
                        package_id: candidate.package_id,
                    });
                }
            }
            planned.push(PlannedRemoval {
                id: package.id.clone(),
                catalog: package.catalog.clone(),
                files: package.files.len(),
                restores,
            });
        }
        Ok(planned)
    }

    /// Uninstall the packages `plan_uninstall` lists, one verified removal at
    /// a time, under one transaction lock.
    ///
    /// Each removal is its own recoverable transaction. When one fails, the
    /// packages already removed stay removed, the rest of the plan stays
    /// installed, and the error names the removed packages from the ledger.
    pub fn uninstall_with(
        &mut self,
        game: &Path,
        selector: &str,
        scope: UninstallScope,
    ) -> Result<Vec<String>> {
        let context = super::withdrawal::TransactionContext::begin(self);
        let store = &mut *context.store;
        let _guard = lock_store(store)?;
        store.ensure_idle()?;
        let plan = store.plan_uninstall(game, selector, scope)?;
        let game = store.transaction_root(game)?;
        let mut removed: Vec<String> = Vec::new();
        let mut commit = super::withdrawal::RemovalCommit::default();
        for step in &plan {
            store.begin_removal(&game, &step.id, &mut commit)?;
            if let Err(error) = store.uninstall_locked(&game, &step.id, &mut commit) {
                let gone = store.removed_from(&game, &plan).unwrap_or(removed);
                return Err(error.context(format!(
                    "stopped at {}; removed [{}]; run 'modn list' for the packages still installed",
                    step.id,
                    gone.join(", ")
                )));
            }
            removed.push(step.id.clone());
        }
        Ok(removed)
    }
}

impl Store {
    fn removed_from(&self, game: &Path, plan: &[PlannedRemoval]) -> Result<Vec<String>> {
        let installed: BTreeSet<String> = self.installed(game)?.into_iter().map(|p| p.id).collect();
        Ok(plan
            .iter()
            .filter(|step| !installed.contains(&step.id))
            .map(|step| step.id.clone())
            .collect())
    }
}

fn resolve(packages: &[ManagedPackage], selector: &str) -> Result<String> {
    if let Some(package) = packages.iter().find(|p| p.id == selector) {
        return Ok(package.id.clone());
    }
    let matches: Vec<&ManagedPackage> = packages
        .iter()
        .filter(|p| {
            p.catalog.as_ref().is_some_and(|c| names(c, selector))
                || p.provider.as_ref().is_some_and(|o| o.package == selector)
        })
        .collect();
    match matches.as_slice() {
        [] => Err(coded(
            ErrorCode::PackageNotFound,
            format!("no managed package matches {selector}; run 'modn list'"),
        )),
        [package] => Ok(package.id.clone()),
        several => bail!(
            "{selector} matches several managed packages: {}; use an ID or a qualified name",
            several
                .iter()
                .map(|p| p.id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

fn names(catalog: &CatalogReference, selector: &str) -> bool {
    selector == catalog.mod_id
        || selector == format!("{}/{}", catalog.game_id, catalog.mod_id)
        || selector == catalog.to_string()
}
