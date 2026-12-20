//! The consent sequencing of one catalog update.
//!
//! [`review_update`] runs the update's download prompt, archive acquisition and
//! re-planning, then previews the target and resolves its capabilities from the
//! plan evidence. [`prepare_update_consent`] refuses uncovered capabilities,
//! runs the update confirmation through [`InstallPrompter`] and returns the
//! separate consent value. This module never reads stdin, writes stderr or
//! prints. The caller keeps text formatting, the writable store and commit
//! output.

use super::consent::{ApprovalResolution, Consent, ExecutableApproval};
use super::digest::{plan_digest, ReleasePreview};
use super::plan::{CatalogPlan, PlanKind, PlannedDependent};
use super::preview::{present_executables, preview_catalog_update};
use super::sequence::{
    acquire_and_replan, DownloadPrompt, InstallPrompter, PrepareConsent, PreparedConsent,
};
use crate::acquisition::{CacheUse, SourceAttempt};
use crate::approval::Capabilities;
use crate::transactions::{CatalogReference, NativeInjectorPolicy};
use anyhow::{bail, Context, Result};
use std::path::Path;

/// Whether an update review may acquire missing archives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum UpdateAcquire {
    /// Review only a plan whose archive is already served.
    ServedOnly,
    /// Confirm the download when interactive, acquire and re-plan from the cache.
    AcquireMissing,
}

/// The facts of the update confirmation of one release.
#[non_exhaustive]
pub struct UpdatePrompt<'a> {
    /// The catalog release that would be updated.
    pub reference: &'a CatalogReference,
    /// Canonical game installation root.
    pub installation: &'a Path,
    /// Installed release version when the bucket lists it; `None` prints "an unlisted release".
    pub installed_version: Option<&'a str>,
    /// Target release version.
    pub version: &'a str,
    /// Managed packages that depend on the release, in catalog order.
    pub dependents: &'a [PlannedDependent],
    /// Declared executable paths the confirmation would approve.
    pub executables: &'a [String],
}

/// The reviewed update after acquisition and preview, before consent.
#[derive(Debug)]
#[non_exhaustive]
pub struct UpdateReview {
    /// Speculative preview when the target archive is served and the plan is not up to date.
    pub preview: Option<ReleasePreview>,
    /// Capability resolution when `preview` is `Some`.
    pub resolution: Option<ApprovalResolution>,
    /// Declared executable paths the preview places that the stored approval and flags do not cover.
    pub pending_executables: Vec<String>,
    /// Every archive acquisition attempt before consent, in order.
    pub attempts: Vec<SourceAttempt>,
    base_approved: Vec<String>,
    interactive: bool,
}

/// Acquire the missing target archive when requested, then review the update plan.
///
/// With [`UpdateAcquire::AcquireMissing`], an interactive review asks
/// [`InstallPrompter::confirm_download`] before any transport work, then
/// acquires the pending archives and re-plans with [`CacheUse::Reuse`]. The
/// target archive is previewed with every declared executable approved to find
/// the present executable paths; the returned resolution names what the flags
/// and stored approval still do not cover.
///
/// # Errors
///
/// Returns a declined download as a cancellation, a changed served archive as
/// an error, or the acquisition, re-planning, preview or plan error unchanged.
pub fn review_update(
    plan: &mut CatalogPlan,
    request: PrepareConsent<'_>,
    acquire: UpdateAcquire,
    prompter: &mut dyn InstallPrompter,
    replan: impl FnOnce(CacheUse) -> Result<CatalogPlan>,
) -> Result<UpdateReview> {
    let PrepareConsent {
        store,
        roots,
        flags,
        allow_executable,
        interactive,
        cache,
        cache_use,
        transport,
        resolver,
        source_policy,
        control,
    } = request;
    let reference = plan.selected.clone();
    let mut attempts = Vec::new();
    if matches!(acquire, UpdateAcquire::AcquireMissing) {
        if interactive {
            let planned = plan
                .order
                .last()
                .context("the update plan has no selected release")?;
            let prompt = DownloadPrompt {
                reference: &reference,
                version: &planned.package.package.version,
                sources: &planned.package.package.sources,
                primary: planned.package.package.primary_source(),
            };
            if !prompter.confirm_download(&prompt)? {
                bail!("{reference}: download cancelled");
            }
        }
        attempts = acquire_and_replan(
            plan,
            cache,
            cache_use,
            transport,
            source_policy,
            resolver,
            control,
            replan,
        )?;
    }
    let PlanKind::Update(update) = &plan.kind else {
        bail!("the plan is not an update");
    };
    let planned = plan
        .order
        .last()
        .context("the update plan has no selected release")?;
    let archive = planned.served.as_ref().map(|served| served.path.clone());
    let mut base_approved = allow_executable.to_vec();
    if let Some(stored) = &planned.stored {
        for path in &stored.executables {
            if !base_approved.contains(path) {
                base_approved.push(path.clone());
            }
        }
    }
    let mut candidate_approvals = base_approved.clone();
    for path in &planned.package.package.executables {
        if !candidate_approvals.contains(path) {
            candidate_approvals.push(path.clone());
        }
    }
    let (preview, resolution, pending_executables) = match (&archive, update.up_to_date) {
        (Some(archive), false) => {
            let preview =
                preview_catalog_update(store, roots, plan, archive, &candidate_approvals)?;
            if let Some(expected) = planned.digest.as_str() {
                if preview.plan.archive_blake3 != expected {
                    bail!("{reference}: source changed after catalog verification");
                }
            }
            let destinations: Vec<&str> = preview
                .plan
                .operations
                .iter()
                .map(|operation| operation.destination.as_str())
                .collect();
            let present = present_executables(&planned.package.package.executables, &destinations);
            let pending = pending_executables(
                &planned.package.package.executables,
                &base_approved,
                &destinations,
            );
            let needed = Capabilities::new(planned.package.package.native_injector, present);
            let resolution =
                ApprovalResolution::new(reference.clone(), needed, planned.stored.clone(), flags);
            (Some(preview), Some(resolution), pending)
        }
        _ => (None, None, Vec::new()),
    };
    Ok(UpdateReview {
        preview,
        resolution,
        pending_executables,
        attempts,
        base_approved,
        interactive,
    })
}

/// Refuse, confirm and record the consent of one reviewed update.
///
/// An uncovered capability refuses unless the review was interactive and only
/// executable paths remain uncovered. An interactive review asks
/// [`InstallPrompter::confirm_update`] after the reviewable check; the approval
/// records the stored and explicit executables plus the uncovered executable
/// paths the confirmation approved.
///
/// # Errors
///
/// Returns an uncovered capability as `APPROVAL_REQUIRED` or
/// `NATIVE_INJECTOR_NOT_ALLOWED`, a blocked preview as an update-blocked error,
/// a declined prompt as a cancellation, or an error when the review has no
/// preview.
pub fn prepare_update_consent(
    plan: &CatalogPlan,
    review: &UpdateReview,
    prompter: &mut dyn InstallPrompter,
) -> Result<PreparedConsent> {
    let preview = review
        .preview
        .as_ref()
        .context("the update review has no preview")?;
    let resolution = review
        .resolution
        .as_ref()
        .context("the update review has no preview")?;
    if !resolution.uncovered.is_empty()
        && (!review.interactive || resolution.uncovered.native_injector)
    {
        resolution.ensure_approved()?;
    }
    if !preview.reviewable() {
        bail!(
            "{}: update blocked; inspect it with --dry-run first",
            plan.selected
        );
    }
    if review.interactive {
        let PlanKind::Update(update) = &plan.kind else {
            bail!("the plan is not an update");
        };
        let planned = plan
            .order
            .last()
            .context("the update plan has no selected release")?;
        let prompt = UpdatePrompt {
            reference: &plan.selected,
            installation: &plan.installation,
            installed_version: update.installed_version.as_deref(),
            version: &planned.package.package.version,
            dependents: &update.dependents,
            executables: &review.pending_executables,
        };
        if !prompter.confirm_update(&prompt)? {
            bail!("{}: update cancelled", plan.selected);
        }
    }
    let mut approved = review.base_approved.clone();
    approved.extend(resolution.uncovered.executables.iter().cloned());
    let approvals = vec![ExecutableApproval::new(plan.selected.clone(), approved)];
    let digest = plan_digest(plan, &approvals, std::slice::from_ref(preview));
    let consent = Consent::new(
        plan.native_injector == NativeInjectorPolicy::Allow,
        approvals,
        digest,
    );
    Ok(PreparedConsent {
        consent,
        attempts: review.attempts.clone(),
    })
}

/// The declared executable paths the preview places and no explicit or stored approval covers.
#[must_use]
pub(super) fn pending_executables(
    declared: &[String],
    explicit: &[String],
    destinations: &[&str],
) -> Vec<String> {
    declared
        .iter()
        .filter(|path| !explicit.contains(path))
        .filter(|path| destinations.contains(&path.as_str()))
        .cloned()
        .collect()
}
