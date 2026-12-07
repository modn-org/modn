use crate::state::Store;

/// One withdrawal policy: who may be removed, which files count, and how the
/// journal treats other pending work.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum WithdrawalKind {
    /// Standalone uninstall and stack rollback: refuse dependents, restore
    /// the next shared claimant, and require an otherwise idle ledger.
    StandaloneUninstall,
    /// Forced cleanup: remove modified owned files after explicit approval.
    ForcedCleanup,
    /// Update replacement: repoint dependents and refuse a shared winner.
    UpdateReplacement,
    /// One member of a multi-package rollback; earlier journals stay pending.
    StackRollback,
}

impl WithdrawalKind {
    pub(super) fn forced(self) -> bool {
        matches!(self, Self::ForcedCleanup)
    }

    pub(super) fn restores_shared(self) -> bool {
        matches!(self, Self::StandaloneUninstall | Self::ForcedCleanup)
    }

    pub(super) fn repoints_dependents(self) -> bool {
        matches!(self, Self::UpdateReplacement)
    }

    pub(super) fn requires_idle(self) -> bool {
        !matches!(self, Self::StackRollback)
    }

    pub(super) fn journal_action(self) -> &'static str {
        if self.forced() {
            "cleanup"
        } else {
            "uninstall"
        }
    }
}

/// The transient state of one removal: its commit label and optional journal ID.
///
/// The caller owns it for the whole operation, so an early error discards the
/// label and the next removal on the same store cannot reuse it.
#[derive(Default)]
pub(crate) struct RemovalCommit {
    package: Option<String>,
    journal_id: Option<String>,
}

impl RemovalCommit {
    pub(crate) fn arm(&mut self, package: String) {
        self.package = Some(package);
    }

    pub(crate) fn set_journal_id(&mut self, journal_id: String) {
        self.journal_id = Some(journal_id);
    }

    pub(super) fn take_package(&mut self) -> Option<String> {
        self.package.take()
    }

    pub(super) fn journal_id(&self) -> Option<&str> {
        self.journal_id.as_deref()
    }
}

/// The scope of one write operation on a `Store`.
///
/// Creating it forgets the record of the previous write; dropping it discards
/// staged approvals that no commit stored. A successful commit sets the new
/// record before this scope drops, so [`Store::committed_operation_id`] stays
/// readable after the operation returns.
pub(crate) struct TransactionContext<'a> {
    pub(crate) store: &'a mut Store,
}

impl<'a> TransactionContext<'a> {
    pub(crate) fn begin(store: &'a mut Store) -> Self {
        store.committed_operation = None;
        Self { store }
    }
}

impl Drop for TransactionContext<'_> {
    fn drop(&mut self) {
        self.store.approvals = crate::approval::ApprovalStage::default();
    }
}
