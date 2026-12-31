use super::provider_install::ProviderInstall;
use super::{DirectOrigin, ManagedPackage, NativeInjectorPolicy};
use crate::planning::InstallPlan;
use crate::state::Store;
use anyhow::Result;
use std::path::{Path, PathBuf};

/// One provider package of an install: its archive, record and approvals.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct ProviderMember {
    /// Archive whose digest the caller checked.
    pub archive: PathBuf,
    /// What the install records.
    pub install: ProviderInstall,
    /// Tool executables the user approved for this package.
    pub approved_executables: Vec<String>,
}

impl ProviderMember {
    /// Install `install` from `archive`.
    #[must_use]
    pub fn new(
        archive: PathBuf,
        install: ProviderInstall,
        approved_executables: Vec<String>,
    ) -> Self {
        Self {
            archive,
            install,
            approved_executables,
        }
    }
}

impl Store {
    /// Install `members` in order, as one unit with one history record.
    ///
    /// `plan` proposes the operations of each member just before its turn, so
    /// game policy sees the files of earlier members. The needs of a member
    /// must be ready when its turn comes, and their links then block an
    /// uninstall. Any failure uninstalls the members that this call installed.
    ///
    /// # Errors
    ///
    /// Returns the refusal of a native library without approval, a missing
    /// need, a package that is already installed, or a transaction error.
    pub fn install_provider_stack(
        &mut self,
        game: &Path,
        members: &[ProviderMember],
        policy: NativeInjectorPolicy,
        mut plan: impl FnMut(&Store, &ProviderMember) -> Result<InstallPlan>,
    ) -> Result<Vec<ManagedPackage>> {
        for member in members {
            member.install.ensure_native_injector_allowed(policy)?;
        }
        let context = super::withdrawal::TransactionContext::begin(self);
        context.store.install_members(
            game,
            members,
            |member| member.install.origin.package.clone(),
            |store, game, stack_id, member| {
                let proposal = plan(&*store, member)?;
                store.install_locked(
                    game,
                    &member.archive,
                    &proposal,
                    None,
                    &member.approved_executables,
                    None,
                    Some(DirectOrigin::Provider(&member.install)),
                    policy,
                    Some(stack_id),
                )
            },
        )
    }
}
