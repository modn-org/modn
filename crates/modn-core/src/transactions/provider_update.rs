use super::catalog::{CatalogInstall, CatalogRelease};
use super::update::{test_fault, Replacement};
use super::{
    lock_store, DirectOrigin, ManagedPackage, NativeInjectorPolicy, ProviderInstall,
    ProviderMember, ProviderNeed,
};
use crate::error::{coded, ErrorCode};
use crate::history::HistoryFile;
use crate::planning::InstallPlan;
use crate::state::Store;
use anyhow::Result;
use std::path::Path;

#[derive(Clone, Copy)]
pub(super) enum Successor<'a> {
    Catalog(&'a CatalogRelease),
    Provider(&'a ProviderInstall),
}

impl<'a> Successor<'a> {
    pub(super) fn name(self) -> String {
        match self {
            Self::Catalog(release) => release.reference.to_string(),
            Self::Provider(install) => install.origin.package.clone(),
        }
    }

    pub(super) fn follows(self, old: &ManagedPackage) -> bool {
        match self {
            Self::Catalog(release) => old.catalog.as_ref() == Some(&release.reference),
            Self::Provider(install) => old
                .provider
                .as_ref()
                .is_some_and(|origin| origin.same_package(&install.origin)),
        }
    }

    pub(super) fn installs(
        self,
        replacing: Replacement<'a>,
    ) -> (Option<CatalogInstall<'a>>, Option<DirectOrigin<'a>>) {
        match self {
            Self::Catalog(release) => {
                let replacing = Some(replacing);
                (Some(CatalogInstall { release, replacing }), None)
            }
            Self::Provider(install) => {
                (None, Some(DirectOrigin::ProviderUpdate(install, replacing)))
            }
        }
    }

    fn version(self) -> Option<&'a str> {
        match self {
            Self::Catalog(release) => release.version.as_deref(),
            Self::Provider(install) => Some(&install.origin.version),
        }
    }

    fn answers(self, need: &ProviderNeed) -> bool {
        match self {
            Self::Catalog(release) => need.catalog.as_ref() == Some(&release.reference),
            Self::Provider(install) => need.package == install.origin.package,
        }
    }
}

impl Store {
    /// Replace managed package `package_id` with another version of the same
    /// provider package, in one recoverable transaction.
    ///
    /// The rules of [`Store::update_catalog_release`] apply. `plan` proposes
    /// the operations under the transaction lock. The needs of the new version
    /// must be ready. With `expected`, which an undo records, the archive must
    /// restore exactly these bytes.
    ///
    /// # Errors
    ///
    /// Returns `PACKAGE_PINNED` for a pinned package, `PLAN_BLOCKED` when
    /// another online mod needs a higher version, `DEPENDENCY_MISSING` for a
    /// need that is not ready, `UNDO_FAILED` for other bytes than `expected`,
    /// the refusal of a native library without approval, or a transaction
    /// error.
    pub fn update_provider_package(
        &mut self,
        game: &Path,
        package_id: &str,
        member: &ProviderMember,
        policy: NativeInjectorPolicy,
        expected: Option<&[HistoryFile]>,
        plan: impl FnOnce(&Self) -> Result<InstallPlan>,
    ) -> Result<ManagedPackage> {
        member.install.ensure_native_injector_allowed(policy)?;
        let context = super::withdrawal::TransactionContext::begin(self);
        let store = &mut *context.store;
        let _guard = lock_store(store)?;
        store.ensure_idle()?;
        let game = store.transaction_root(game)?;
        let proposal = plan(store)?;
        if let Some(expected) = expected {
            store.verify_restored_bytes(&member.archive, &proposal, expected)?;
        }
        store.update_locked(
            &game,
            package_id,
            &member.archive,
            &proposal,
            Successor::Provider(&member.install),
            &member.approved_executables,
            policy,
            test_fault(),
        )
    }

    /// Refuse `install` as the successor of `old` when another online mod
    /// needs a higher version.
    ///
    /// # Errors
    ///
    /// Returns `PLAN_BLOCKED` with the name of that mod, or a state error.
    pub fn ensure_provider_dependents_accept(
        &self,
        game: &Path,
        old: &ManagedPackage,
        install: &ProviderInstall,
    ) -> Result<()> {
        self.ensure_online_dependents_accept(game, old, Successor::Provider(install))
    }

    /// Refuse `release` as the successor of `old` when an online mod needs a
    /// higher version.
    ///
    /// # Errors
    ///
    /// Returns `PLAN_BLOCKED` with the name of that mod, or a state error.
    pub fn ensure_release_dependents_accept(
        &self,
        game: &Path,
        old: &ManagedPackage,
        release: &CatalogRelease,
    ) -> Result<()> {
        self.ensure_online_dependents_accept(game, old, Successor::Catalog(release))
    }

    pub(super) fn ensure_online_dependents_accept(
        &self,
        game: &Path,
        old: &ManagedPackage,
        successor: Successor<'_>,
    ) -> Result<()> {
        for dependent in self.dependents_of(game, &old.id)? {
            let Some(declared) = &dependent.declarations else {
                continue;
            };
            let refused = declared
                .provider_needs
                .iter()
                .find(|need| successor.answers(need) && !need.accepts(successor.version()));
            if let Some(need) = refused {
                let name = dependent
                    .provider
                    .map_or(dependent.id, |origin| origin.package);
                return Err(coded(
                    ErrorCode::PlanBlocked,
                    format!(
                        "{name} needs {} {}; update or uninstall it first",
                        need.package,
                        need.requirement()
                    ),
                ));
            }
        }
        Ok(())
    }
}
