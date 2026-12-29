//! Deterministic, metadata-only plans. No game writes or extraction.
mod adoption;
pub use adoption::*;
pub(crate) mod case_collision;
mod destination;
pub(crate) mod disk_names;
pub(crate) use destination::existing_destination_issue;
mod preview;
pub use preview::{preview, preview_fomod_install, FomodPreview};
mod resolve;
use resolve::issue;
pub use resolve::resolve;
pub(crate) use resolve::{
    approved_tool_executable, insert_destination, is_replaced, prohibited_archive_entry,
    prohibited_payload, RequestedFile, RequestedPlan,
};
mod types;
pub use types::{
    InstallPlan, PlanIssue, PlanRequest, PlanStatus, PlannedFile, PreviewMode, ResolveRequest,
};

#[cfg(test)]
mod destination_properties;
