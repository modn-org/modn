//! Game discovery, archive inspection, and guarded management of legacy archives.
#![warn(missing_docs)]
#![deny(
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::must_use_candidate,
    clippy::return_self_not_must_use,
    clippy::missing_panics_doc
)]
pub mod acquisition;
/// Durable per-mod approval of native-injector and executable capabilities.
pub mod approval;
pub mod archive;
/// Deterministic content digest for bucket update reporting.
pub mod bucket_digest;
/// Versioned bucket metadata, validation and local registration.
pub mod buckets;
pub mod catalog_pipeline;
/// Stateless upstream release checks for catalog authoring tools.
pub mod checkver;
/// Report overlapping file claims between managed packages of a profile.
pub mod conflicts;
/// Resolve module-declared content roots below a known folder.
pub mod content_root;
/// Snapshot deploy-tool outputs and restore their before-state.
pub mod deploy;
/// Find installed games by matching store libraries with module store identities.
pub mod detection;
/// The rotated diagnostics log file of failed operations.
pub mod diagnostics_log;
/// Validate game installations with the selected game module.
pub mod discovery;
pub mod error;
/// Deterministic FOMOD installer resolution into ordinary install plans.
pub mod fomod;
/// Local, sandboxed Lua game module inspection without host filesystem capabilities.
pub mod game_modules;
mod git;
/// Durable history of committed install, update and uninstall operations.
pub mod history;
mod integrity;
pub mod inventory;
/// Prepare and perform a validated game launch.
pub mod launch;
/// Resolve every manager-owned location once per command.
pub mod manager_roots;
/// Pinned catalog media, downloaded on request into the cache.
pub mod media;
/// Path text for people: Windows canonical paths without the verbatim prefix.
pub mod path_text;
/// The read-only installation plan document and its review identity.
pub mod plan_document;
pub mod planning;
pub(crate) mod process;
mod profile_priority;
/// Named per-game profiles and their package priority order.
pub mod profiles;
pub mod progress;
/// Inventory detected game files and produce diagnostic findings.
pub mod scan;
/// The archives this PC seeds to peers, and the limits on seeding.
pub mod seeding;
/// Persist game registrations and manager-owned file manifests.
pub mod state;
pub mod stores;
pub mod themes;
pub mod transactions;
/// Reverse one committed operation from the operation history.
pub use transactions::undo;
#[cfg(test)]
extern crate self as modn_core;
#[cfg(test)]
#[path = "../tests/support/main_bucket.rs"]
mod test_support;
