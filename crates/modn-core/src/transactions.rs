//! Exclusive journaled transactions with rollback and recovery guarantees.
mod adoption;
mod catalog;
#[cfg(test)]
mod catalog_tests;
pub mod claim;
#[cfg(test)]
mod claim_tests;
mod conflicts;
#[cfg(test)]
mod conflicts_tests;
mod content;
mod controlled_io;
mod created_dirs;
#[cfg(test)]
mod created_dirs_tests;
mod directory;
pub(crate) use directory::case_key as directory_candidate_key;
pub(crate) use directory::ownership_key;
mod cleanup;
mod commit;
mod direct_origin;
mod directory_ledger;
#[cfg(test)]
mod generic_tests;
#[cfg(test)]
mod hash_tests;
#[cfg(test)]
mod history_release_tests;
#[cfg(test)]
mod history_tests;
mod install;
pub(crate) mod journal;
#[cfg(test)]
mod journal_state_tests;
mod kept_archive;
#[cfg(test)]
mod lifecycle_tests;
mod native_injector;
#[cfg(test)]
mod needed_archive_tests;
mod new_paths;
pub(crate) mod nexus;
#[cfg(test)]
mod nexus_tests;
mod override_recovery;
#[cfg(test)]
mod override_recovery_tests;
#[cfg(test)]
mod override_tests;
mod planned;
#[cfg(test)]
mod profile_apply_crash_tests;
#[cfg(test)]
mod profile_apply_tests;
#[cfg(test)]
mod profile_join_tests;
mod profile_materialize;
#[cfg(test)]
mod profile_order_tests;
#[cfg(test)]
mod profile_repair_tests;
mod profile_switch;
#[cfg(test)]
mod profile_toggle_crash_tests;
#[cfg(test)]
mod profile_toggle_tests;
#[cfg(test)]
mod progress_tests;
pub(crate) mod provider;
mod provider_install;
mod provider_stack;
#[cfg(test)]
mod provider_tests;
mod provider_update;
#[cfg(test)]
mod provider_update_tests;
mod recovery;
mod restore;
#[cfg(test)]
mod restore_crash_tests;
mod restore_recovery;
#[cfg(test)]
mod restore_sevenz_tests;
#[cfg(test)]
mod restore_tests;
#[cfg(test)]
mod roots_tests;
mod settings;
mod stack;
mod staging;
mod standing;
pub(crate) use settings::{in_folders, meets_folders};
pub(crate) use standing::{path_key, Standing};
#[cfg(test)]
mod settings_tests;
#[cfg(test)]
mod tests;
mod undo_digests;
#[cfg(test)]
mod undo_digests_tests;
#[cfg(test)]
mod undo_stack_tests;
mod uninstall;
mod uninstall_plan;
#[cfg(test)]
mod uninstall_plan_tests;
mod update;
mod update_changes;
#[cfg(test)]
mod update_shared_tests;
#[cfg(test)]
mod update_tests;
mod validation;
pub(crate) mod verified_members;
#[cfg(test)]
mod verified_members_tests;
mod withdrawal;
#[cfg(test)]
mod withdrawal_tests;

pub use adoption::AdoptionApproval;
pub use catalog::{
    CatalogConflict, CatalogDependency, CatalogReference, CatalogRelease, DependencyState,
    RecordedDependency, ReleaseDeclarations,
};
pub use cleanup::CleanupApproval;
pub(crate) use direct_origin::DirectOrigin;
use direct_origin::OriginRecord;
pub(crate) use journal::{lock_store, lock_transactions};
pub use journal::{ManagedPackage, OwnedFile};
pub use native_injector::{
    NativeInjectorNotAllowed, NativeInjectorPolicy, NATIVE_INJECTOR_FLAG,
    NATIVE_INJECTOR_NOT_ALLOWED,
};
pub use nexus::NexusProvenance;
pub(crate) use profile_materialize::{member_order, write_ranks};
pub use profile_materialize::{
    PackageRepair, PriorityReport, ProfileApply, ProfileToggle, ToggleAction, ToggleChange,
};
pub use profile_switch::{
    plan_profile_switch, profile_switch, PathAction, PlannedPath, ProfileSwitchOptions,
    ProfileSwitchOutcome, ProfileSwitchPlan, UnchangedPath,
};
pub use provider::ProviderProvenance;
pub use provider_install::{ProviderInstall, ProviderNeed, ProviderNeedState};
pub use provider_stack::ProviderMember;
pub use stack::StackMember;
pub use uninstall_plan::{PlannedRemoval, PlannedRestore, UninstallScope};
pub use update_changes::UpdateChanges;
pub(crate) use validation::validate_transaction_root;

pub mod undo;
mod witness;
pub use undo::{conflict, inverse, UndoConflict, UndoRestore};
