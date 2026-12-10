//! Deterministic, metadata-only plans. No game writes or extraction.
mod adoption;
pub use adoption::*;
mod destination;
pub(crate) use destination::existing_destination_issue;
mod preview;
pub(crate) use preview::preview_install_zip_optional_appdata;
pub use preview::{
    preview_fomod_install, preview_install_zip, preview_install_zip_with_appdata,
    preview_install_zip_with_appdata_permissions, preview_install_zip_with_claims,
    preview_install_zip_with_permissions, preview_update_with_appdata, preview_update_with_claims,
    preview_update_with_permissions, FomodPreview,
};
mod resolve;
use resolve::issue;
pub(crate) use resolve::{
    approved_tool_executable, insert_destination, is_replaced, prohibited_archive_entry,
    prohibited_payload, resolve_with_permissions, RequestedFile, RequestedPlan,
};
pub use resolve::{resolve, resolve_with_claims};
mod types;
pub use types::{InstallPlan, PlanIssue, PlanStatus, PlannedFile};

#[cfg(test)]
mod destination_properties;
