use super::catalog::CatalogRelease;
use super::install::Fault;
use super::journal::{lock_store, mark_committed, ManagedPackage, Roots};
use super::native_injector::NativeInjectorPolicy;
use super::provider_update::Successor;
use super::standing::Standing;
use super::withdrawal::RemovalCommit;
use crate::archive::inspect;
use crate::error::{coded, ErrorCode};
use crate::history::HistoryFile;
use crate::planning::InstallPlan;
use crate::state::Store;
use anyhow::{anyhow, bail, Context, Result};
use rusqlite::{params, Transaction};
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Clone, Copy)]
enum Link {
    Dependencies,
    Dependents,
}

#[derive(Clone, Copy)]
pub(crate) struct Replacement<'a> {
    pub(super) package_id: &'a str,
    pub(super) journal_id: &'a str,
}

#[cfg(feature = "test-instruction-budget")]
pub(super) fn test_fault() -> Option<Fault> {
    std::env::var("MODN_TEST_UPDATE_FAULT_AFTER")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .map(Fault::FailAfter)
}

#[cfg(not(feature = "test-instruction-budget"))]
pub(super) const fn test_fault() -> Option<Fault> {
    None
}

impl Store {
    /// Replace managed package `package_id` with another release of the same
    /// catalog mod, in one recoverable transaction.
    ///
    /// The old release moves aside under a pending uninstall journal. The new
    /// release then installs with the same checks as
    /// [`Store::install_catalog_release_with_permissions`], except that the old
    /// package's ownership does not block it. One SQLite commit retires the
    /// old package, records the new one and moves its dependents' links to the
    /// new package. A failure before that commit restores the old release
    /// under its package ID. After an interruption, [`Store::recover`] does
    /// the same. An update never overwrites a file that Modn does not own.
    ///
    /// The new release keeps the priority of the old one in every profile. It
    /// writes only the shared files that it wins in the active profile. When it
    /// no longer writes a shared file that the old release won, the next
    /// claimant's verified bytes return. The update refuses before any change
    /// when that claimant's archive is missing.
    ///
    /// A build with the `test-instruction-budget` feature may inject a stop
    /// through `MODN_TEST_UPDATE_FAULT_AFTER`, so integration tests can
    /// observe the rollback through the real command. Regular builds compile
    /// that hook out.
    #[expect(
        clippy::too_many_arguments,
        reason = "the public update keeps the explicit native-injector policy beside the release"
    )]
    pub fn update_catalog_release(
        &mut self,
        game: &Path,
        package_id: &str,
        archive: &Path,
        proposal: &InstallPlan,
        release: &CatalogRelease,
        policy: NativeInjectorPolicy,
        approved: &[String],
    ) -> Result<ManagedPackage> {
        self.update_inner(
            game,
            package_id,
            archive,
            proposal,
            release,
            approved,
            policy,
            test_fault(),
        )
    }

    /// Replace `package_id` with another release only when `archive` restores
    /// the bytes that `expected` records for every `(root, destination)`.
    ///
    /// Undo uses this entry point: the archive is verified before the update
    /// starts, so a changed module selection refuses with `UNDO_FAILED`
    /// instead of committing different bytes than the history record.
    #[expect(
        clippy::too_many_arguments,
        reason = "the checked update keeps the recorded restore expectations explicit"
    )]
    pub fn update_catalog_release_checked(
        &mut self,
        game: &Path,
        package_id: &str,
        archive: &Path,
        proposal: &InstallPlan,
        release: &CatalogRelease,
        policy: NativeInjectorPolicy,
        approved: &[String],
        expected: &[HistoryFile],
    ) -> Result<ManagedPackage> {
        let context = super::withdrawal::TransactionContext::begin(self);
        context.store.update_catalog_release_checked_scoped(
            game, package_id, archive, proposal, release, policy, approved, expected,
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the checked update keeps the recorded restore expectations explicit"
    )]
    fn update_catalog_release_checked_scoped(
        &mut self,
        game: &Path,
        package_id: &str,
        archive: &Path,
        proposal: &InstallPlan,
        release: &CatalogRelease,
        policy: NativeInjectorPolicy,
        approved: &[String],
        expected: &[HistoryFile],
    ) -> Result<ManagedPackage> {
        self.verify_restored_bytes(archive, proposal, expected)?;
        self.update_inner(
            game,
            package_id,
            archive,
            proposal,
            release,
            approved,
            policy,
            test_fault(),
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "tests inject a fault into the public update"
    )]
    pub(super) fn update_inner(
        &mut self,
        game: &Path,
        package_id: &str,
        archive: &Path,
        proposal: &InstallPlan,
        release: &CatalogRelease,
        approved: &[String],
        policy: NativeInjectorPolicy,
        fault: Option<Fault>,
    ) -> Result<ManagedPackage> {
        let context = super::withdrawal::TransactionContext::begin(self);
        let store = &mut *context.store;
        release.ensure_native_injector_allowed(policy)?;
        let _guard = lock_store(store)?;
        store.ensure_idle()?;
        let game = store.transaction_root(game)?;
        store.update_locked(
            &game,
            package_id,
            archive,
            proposal,
            Successor::Catalog(release),
            approved,
            policy,
            fault,
        )
    }

    /// Replace `package_id` after re-planning it under the transaction lock.
    ///
    /// The archive is inspected before `plan` runs, and the pinned target check
    /// runs before the closure, so neither a malformed archive nor a pinned
    /// package executes game policy. The closure receives the archive, the
    /// installed package and read-only state; its error propagates unchanged
    /// before any journal entry or game file is written. Every other check is
    /// the one [`Store::update_catalog_release`] performs, including the
    /// pinned-dependent, dependency and dependency-cycle checks.
    #[expect(
        clippy::too_many_arguments,
        reason = "the planned update keeps the release, policy, approvals and re-planning closure explicit"
    )]
    pub fn update_catalog_release_planned(
        &mut self,
        game: &Path,
        package_id: &str,
        archive: &Path,
        release: &CatalogRelease,
        policy: NativeInjectorPolicy,
        approved: &[String],
        plan: impl FnOnce(&Path, &ManagedPackage, &Store) -> Result<InstallPlan>,
    ) -> Result<ManagedPackage> {
        let context = super::withdrawal::TransactionContext::begin(self);
        let store = &mut *context.store;
        release.ensure_native_injector_allowed(policy)?;
        let _guard = lock_store(store)?;
        store.ensure_idle()?;
        let game = store.transaction_root(game)?;
        let old = store.installed_package(&game, package_id)?;
        old.ensure_unpinned()?;
        let _ = inspect(archive)?;
        let proposal = plan(archive, &old, &*store)?;
        store.update_locked(
            &game,
            package_id,
            archive,
            &proposal,
            Successor::Catalog(release),
            approved,
            policy,
            test_fault(),
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the locked update keeps the release, proposal, policy and fault injection explicit"
    )]
    pub(super) fn update_locked(
        &mut self,
        game: &Path,
        package_id: &str,
        archive: &Path,
        proposal: &InstallPlan,
        successor: Successor<'_>,
        approved: &[String],
        policy: NativeInjectorPolicy,
        fault: Option<Fault>,
    ) -> Result<ManagedPackage> {
        self.record_settings_folders(game, &proposal.settings_folders)?;
        self.release_changed_settings()?;
        let old = self.installed_package(game, package_id)?;
        old.ensure_unpinned()?;
        if let Successor::Catalog(release) = successor {
            self.check_pinned_dependents(game, &old, release)?;
        }
        if !successor.follows(&old) {
            bail!(
                "managed package {package_id} was not installed from {}",
                successor.name()
            );
        }
        self.ensure_online_dependents_accept(game, &old, successor)?;
        if old.archive_blake3 == proposal.archive_blake3 {
            return Err(coded(
                ErrorCode::AlreadyInstalled,
                format!(
                    "{} is already installed from this archive",
                    successor.name()
                ),
            ));
        }
        let needs = match successor {
            Successor::Catalog(release) => self.ready_dependencies(game, &release.dependencies)?,
            Successor::Provider(install) => {
                self.ready_provider_needs(game, install, Some(package_id))?
            }
        };
        self.ensure_no_cycle(&successor.name(), package_id, needs)?;
        self.control.checkpoint()?;
        if let Successor::Catalog(release) = successor {
            self.keep_archive(archive, &proposal.archive_blake3, Some(release), None)?;
        }
        let mut commit = RemovalCommit::default();
        let rewritten = Standing::of(self, game, package_id)?.written_paths(proposal);
        let journal_id =
            self.withdraw_for_update_locked(game, package_id, &rewritten, None, &mut commit)?;
        let (catalog, origin) = successor.installs(Replacement {
            package_id,
            journal_id: &journal_id,
        });
        match self.install_locked(
            game, archive, proposal, fault, approved, catalog, origin, policy, None,
        ) {
            Ok(package) => {
                self.prune_created(&Roots {
                    game: game.to_path_buf(),
                    content: proposal.content_root.clone(),
                })
                .context("update committed; folder cleanup incomplete, run 'modn recover'")?;
                Ok(package)
            }
            Err(err) if matches!(fault, Some(Fault::CrashAfter(_))) => Err(err),
            Err(err) => {
                if let Err(recovery) = self.recover_locked() {
                    return Err(anyhow!(
                        "{err:#}; update rollback incomplete: {recovery:#}; run 'modn recover'"
                    ));
                }
                if self.installed(game)?.iter().any(|p| p.id == package_id) {
                    Err(err.context(format!("update rolled back; {package_id} stays installed")))
                } else {
                    Err(err.context("update committed; cleanup incomplete, run 'modn recover'"))
                }
            }
        }
    }

    pub(crate) fn installed_package(
        &self,
        game: &Path,
        package_id: &str,
    ) -> Result<ManagedPackage> {
        self.installed(game)?
            .into_iter()
            .find(|package| package.id == package_id)
            .ok_or_else(|| {
                coded(
                    ErrorCode::PackageNotFound,
                    format!("managed package {package_id} not found for selected game"),
                )
            })
    }

    pub(crate) fn ensure_no_cycle(
        &self,
        name: &str,
        package_id: &str,
        needs: Vec<String>,
    ) -> Result<()> {
        let needs_old = self.linked(vec![package_id.to_owned()], Link::Dependents)?;
        let reached = self.linked(needs, Link::Dependencies)?;
        if let Some(cycle) = reached.into_iter().find(|id| needs_old.contains(id)) {
            return Err(coded(
                ErrorCode::PlanBlocked,
                format!(
                    "{name} would depend on {cycle}, which needs {package_id}: a dependency cycle"
                ),
            ));
        }
        Ok(())
    }

    fn linked(&self, start: Vec<String>, link: Link) -> Result<BTreeSet<String>> {
        let query = match link {
            Link::Dependencies => {
                "SELECT dependency_id FROM package_dependencies WHERE package_id=?1"
            }
            Link::Dependents => {
                "SELECT package_id FROM package_dependencies WHERE dependency_id=?1"
            }
        };
        let mut statement = self.connection.prepare(query)?;
        let mut found = BTreeSet::new();
        let mut queue = start;
        while let Some(id) = queue.pop() {
            if !found.insert(id.clone()) {
                continue;
            }
            for next in statement.query_map([&id], |row| row.get::<_, String>(0))? {
                queue.push(next?);
            }
        }
        Ok(found)
    }

    fn check_pinned_dependents(
        &self,
        game: &Path,
        old: &ManagedPackage,
        release: &CatalogRelease,
    ) -> Result<()> {
        for dependent in self.dependents_of(game, &old.id)? {
            if !dependent.pinned {
                continue;
            }
            for requirement in self
                .recorded_dependencies(&dependent.id)?
                .unwrap_or_default()
            {
                if requirement.reference != release.reference {
                    continue;
                }
                if let Some(text) = requirement.requirement {
                    let accepted = release.version.as_deref().is_some_and(|version| {
                        crate::buckets::VersionReq::parse(&text)
                            .ok()
                            .and_then(|req| req.matches(version).ok())
                            .unwrap_or(false)
                    });
                    if !accepted {
                        return Err(coded(
                            ErrorCode::PackagePinned,
                            format!(
                                "managed package {} is pinned and requires {} {text}",
                                dependent.id, release.reference
                            ),
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    /// Managed packages whose recorded dependencies include `package_id`.
    pub fn dependents_of(&self, game: &Path, package_id: &str) -> Result<Vec<ManagedPackage>> {
        let mut statement = self
            .connection
            .prepare("SELECT package_id FROM package_dependencies WHERE dependency_id=?1")?;
        let ids = statement
            .query_map([package_id], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(self
            .installed(game)?
            .into_iter()
            .filter(|package| ids.contains(&package.id))
            .collect())
    }
}

pub(super) fn vacate(tx: &Transaction<'_>, replaced: Replacement<'_>) -> Result<()> {
    let package_id = replaced.package_id;
    tx.execute(
        "DELETE FROM managed_directories WHERE package_id=?1",
        [package_id],
    )?;
    tx.execute(
        "DELETE FROM managed_files WHERE package_id=?1",
        [package_id],
    )?;
    tx.execute("DELETE FROM file_claims WHERE package_id=?1", [package_id])?;
    super::catalog::forget(tx, package_id)?;
    super::nexus::forget(tx, package_id)?;
    super::provider::forget(tx, package_id)?;
    tx.execute(
        "DELETE FROM managed_package_releases WHERE package_id=?1",
        [package_id],
    )?;
    Ok(())
}

pub(super) fn retire(
    tx: &Transaction<'_>,
    replaced: Replacement<'_>,
    successor: &str,
) -> Result<()> {
    tx.execute(
        "UPDATE package_dependencies SET dependency_id=?2 WHERE dependency_id=?1",
        params![replaced.package_id, successor],
    )?;
    tx.execute(
        "DELETE FROM managed_packages WHERE id=?1",
        [replaced.package_id],
    )?;
    mark_committed(tx, replaced.journal_id, "replaced release")?;
    Ok(())
}
