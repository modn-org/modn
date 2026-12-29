use super::install::Fault;
use super::journal::JournalAction;
use crate::state::Store;
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum WithdrawalKind {
    StandaloneUninstall,
    ForcedCleanup,
    UpdateReplacement,
    StackRollback,
}

impl WithdrawalKind {
    pub(super) fn forced(self) -> bool {
        matches!(self, Self::ForcedCleanup)
    }

    pub(super) fn restores_shared(self) -> bool {
        !matches!(self, Self::StackRollback)
    }

    pub(super) fn repoints_dependents(self) -> bool {
        matches!(self, Self::UpdateReplacement)
    }

    pub(super) fn requires_idle(self) -> bool {
        !matches!(self, Self::StackRollback)
    }

    pub(super) fn journal_action(self) -> JournalAction {
        if self.forced() {
            JournalAction::Cleanup
        } else {
            JournalAction::Uninstall
        }
    }
}

pub(super) struct Withdrawal<'a> {
    pub(super) kind: WithdrawalKind,
    pub(super) fault: Option<Fault>,
    pub(super) allowed_dependents: &'a BTreeSet<String>,
    pub(super) rewritten_paths: &'a BTreeSet<String>,
}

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
