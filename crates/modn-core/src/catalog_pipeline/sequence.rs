//! The consent-to-commit sequencing of one catalog install or stack.
//!
//! [`prepare_release_consent`] and [`prepare_stack_consent`] run the steps the
//! command used to sequence itself: the download prompt, archive acquisition
//! and re-planning, the speculative executable preview, the capability
//! resolution, the install confirmation, and the digest consent. Every prompt
//! goes through the caller-supplied [`InstallPrompter`]; this module never
//! reads stdin, writes stderr or prints. The caller keeps only its text
//! formatting, the writable store and the output of the commit.

use super::acquire::{acquire_pending, archives_of, AcquiredArchives};
use super::consent::{
    executable_approvals, ApprovalResolution, ConfirmedStack, Consent, ExecutableApproval,
};
use super::plan::{CatalogPlan, PlannedRelease};
use super::preview::{
    preview_catalog_install, preview_selected_release, resolve_selected_approval,
};
use super::update_sequence::UpdatePrompt;
use crate::acquisition::{
    ArchiveCache, CacheUse, ReleaseResolver, SourceAttempt, SourcePolicy, SourceTransport,
};
use crate::approval::Capabilities;
use crate::buckets::PackageSource;
use crate::error::{coded, ErrorCode};
use crate::manager_roots::ManagerRoots;
use crate::progress::OperationControl;
use crate::state::Store;
use crate::transactions::CatalogReference;
use anyhow::{bail, Context, Result};
use std::collections::BTreeMap;
use std::path::Path;

/// The interactive prompts of one catalog install, supplied by the caller.
///
/// Each method returns whether the user approved. The core sequences the
/// prompts with acquisition, re-planning and resolution; the caller decides
/// how to ask and how to render each prompt.
pub trait InstallPrompter {
    /// Ask whether the archive of one release may be downloaded.
    ///
    /// # Errors
    ///
    /// Returns the caller's prompt error unchanged.
    fn confirm_download(&mut self, prompt: &DownloadPrompt<'_>) -> Result<bool>;

    /// Ask whether one release may be installed.
    ///
    /// # Errors
    ///
    /// Returns the caller's prompt error unchanged.
    fn confirm_release(&mut self, prompt: &ReleasePrompt<'_>) -> Result<bool>;

    /// Ask whether every member of one stack may be installed.
    ///
    /// # Errors
    ///
    /// Returns the caller's prompt error unchanged.
    fn confirm_stack(&mut self, prompt: &StackPrompt<'_>) -> Result<bool>;

    /// Ask whether one installed release may be updated.
    ///
    /// # Errors
    ///
    /// Returns the caller's prompt error unchanged.
    fn confirm_update(&mut self, prompt: &UpdatePrompt<'_>) -> Result<bool>;
}

/// The facts of the download confirmation of one release.
#[non_exhaustive]
pub struct DownloadPrompt<'a> {
    /// The release whose archive would be downloaded.
    pub reference: &'a CatalogReference,
    /// Version of that release.
    pub version: &'a str,
    /// Every artifact source of that release.
    pub sources: &'a [PackageSource],
    /// Primary source of that release.
    pub primary: &'a PackageSource,
}

/// The facts of the install confirmation of one release.
#[non_exhaustive]
pub struct ReleasePrompt<'a> {
    /// The release that would be installed.
    pub reference: &'a CatalogReference,
    /// Canonical game installation root.
    pub installation: &'a Path,
    /// Number of files the preview would write.
    pub files: usize,
    /// Executable paths the confirmation would approve.
    pub executables: &'a [String],
}

/// The facts of the install confirmation of one stack.
#[non_exhaustive]
pub struct StackPrompt<'a> {
    /// Canonical game installation root.
    pub installation: &'a Path,
    /// One entry per stack member, in install order.
    pub members: &'a [StackMemberPrompt<'a>],
    /// Executable paths the confirmation would approve.
    pub executables: &'a [String],
}

/// The facts of one stack member in a [`StackPrompt`].
#[non_exhaustive]
pub struct StackMemberPrompt<'a> {
    /// The catalog identity of the member.
    pub reference: CatalogReference,
    /// Version of the member release.
    pub version: &'a str,
    /// Whether the plan already has a verified archive of the member.
    pub served: bool,
    /// Every artifact source of the member release.
    pub sources: &'a [PackageSource],
    /// Primary source of the member release.
    pub primary: &'a PackageSource,
}

/// Everything the consent sequencing reads, except prompts and output.
#[non_exhaustive]
pub struct PrepareConsent<'a> {
    /// Read-only manager state for previews, when one exists.
    pub store: Option<&'a Store>,
    /// The manager-owned locations for the module registry and archive cache.
    pub roots: &'a ManagerRoots,
    /// The command-line grants, as data.
    pub flags: &'a Capabilities,
    /// The explicit `--allow-executable` paths, for the speculative preview.
    pub allow_executable: &'a [String],
    /// Whether the caller may prompt through the supplied prompter.
    pub interactive: bool,
    /// The verified archive cache of the manager profile.
    pub cache: &'a ArchiveCache,
    /// Whether a verified cache entry may serve a release.
    pub cache_use: CacheUse,
    /// Network transport for artifact sources.
    pub transport: &'a dyn SourceTransport,
    /// Resolver for Git, Nexus and provider metadata steps.
    pub resolver: &'a dyn ReleaseResolver,
    /// Timeout and retry policy of each source.
    pub source_policy: SourcePolicy,
    /// Progress and cancellation of the whole operation.
    pub control: &'a OperationControl,
}

impl<'a> PrepareConsent<'a> {
    /// Build one consent preparation request.
    #[must_use]
    #[expect(
        clippy::too_many_arguments,
        reason = "the request keeps the store, roots, flags, cache and acquisition seams explicit"
    )]
    pub fn new(
        store: Option<&'a Store>,
        roots: &'a ManagerRoots,
        flags: &'a Capabilities,
        allow_executable: &'a [String],
        interactive: bool,
        cache: &'a ArchiveCache,
        cache_use: CacheUse,
        transport: &'a dyn SourceTransport,
        resolver: &'a dyn ReleaseResolver,
        source_policy: SourcePolicy,
        control: &'a OperationControl,
    ) -> Self {
        Self {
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
        }
    }
}

/// The consent of one prepared install, with its acquisition attempts.
#[derive(Debug)]
#[non_exhaustive]
pub struct PreparedConsent {
    /// The consent the caller passes to the commit routine.
    pub consent: Consent,
    /// Every archive acquisition attempt before the consent, in order.
    pub attempts: Vec<SourceAttempt>,
}

/// Acquire the pending archives of `plan`, re-plan from the cache, and apply the acquisition.
///
/// `replan` receives [`CacheUse::Reuse`]: the batch just verified and cached
/// these archives, so the fresh plan reads them back even after `--no-cache`.
/// The acquired archives keep their serving source, path and verified digest
/// on the fresh plan.
///
/// # Errors
///
/// Returns the acquisition error unchanged, or the error of `replan`.
#[expect(
    clippy::too_many_arguments,
    reason = "the acquisition keeps the cache, transport, resolver and control explicit beside the re-plan"
)]
pub fn acquire_and_replan(
    plan: &mut CatalogPlan,
    cache: &ArchiveCache,
    cache_use: CacheUse,
    transport: &dyn SourceTransport,
    source_policy: SourcePolicy,
    resolver: &dyn ReleaseResolver,
    control: &OperationControl,
    replan: impl FnOnce(CacheUse) -> Result<CatalogPlan>,
) -> Result<Vec<SourceAttempt>> {
    let acquired = acquire_pending(
        plan,
        cache,
        cache_use,
        transport,
        source_policy,
        resolver,
        control,
    )?;
    *plan = replan(CacheUse::Reuse)?;
    acquired.apply_to(plan);
    Ok(acquired.attempts)
}

/// Run the consent sequencing of the selected release of `plan`.
///
/// When the selected release has no archive, the download confirmation runs
/// first (when interactive) and the pending archives are acquired and
/// re-planned. A speculative preview then decides the capabilities the
/// release needs. An uncovered native injector refuses even interactively;
/// uncovered executable paths refuse unless interactive, where the install
/// confirmation approves them. The returned consent digests the reviewed
/// plan and the approved previews.
///
/// # Errors
///
/// Returns a declined prompt as a cancellation, an uncovered capability as
/// `APPROVAL_REQUIRED` or `NATIVE_INJECTOR_NOT_ALLOWED`, a blocked preview as
/// `PLAN_BLOCKED`, or the acquisition, re-planning or preview error unchanged.
pub fn prepare_release_consent(
    plan: &mut CatalogPlan,
    request: PrepareConsent<'_>,
    prompter: &mut dyn InstallPrompter,
    replan: impl FnOnce(CacheUse) -> Result<CatalogPlan>,
) -> Result<PreparedConsent> {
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
    if selected_release(plan).served.is_none() {
        if interactive {
            let planned = selected_release(plan);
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
    let selected = resolve_selected_approval(store, roots, plan, allow_executable, flags)?;
    let resolution = selected.resolution;
    let pending = resolution.uncovered.executables.clone();
    let mut approved = resolution.approved_executables();
    let no_archive = || format!("{reference}: the plan has no archive to install");
    let mut preview = selected.preview.with_context(no_archive)?;
    if !resolution.uncovered.is_empty() && (!interactive || resolution.uncovered.native_injector) {
        resolution.ensure_approved()?;
    }
    if interactive && !pending.is_empty() {
        approved.extend(pending.iter().cloned());
        preview =
            preview_selected_release(store, roots, plan, &approved)?.with_context(no_archive)?;
    }
    if !preview.reviewable() {
        return Err(coded(
            ErrorCode::PlanBlocked,
            format!("{reference}: installation blocked; inspect with --dry-run first"),
        ));
    }
    if interactive {
        let prompt = ReleasePrompt {
            reference: &reference,
            installation: &plan.installation,
            files: preview.plan.operations.len(),
            executables: &pending,
        };
        if !prompter.confirm_release(&prompt)? {
            bail!("{reference}: installation cancelled");
        }
    }
    let approvals = vec![ExecutableApproval::new(reference, approved)];
    let consent = Consent::reviewed(plan, approvals, std::slice::from_ref(&preview));
    Ok(PreparedConsent { consent, attempts })
}

/// Run the consent sequencing of every member of the stack `plan`.
///
/// The stack confirmation records the members, versions, order and coverage
/// evidence before the prompt. After the prompt, the pending archives are
/// acquired and re-planned and the confirmed facts are verified: a changed
/// stack is a `PLAN_STALE` refusal that writes nothing. Approvals pair with
/// their member by reference. An uncovered native injector refuses before the
/// prompt; uncovered executable paths refuse unless interactive, where the
/// stack confirmation approves them.
///
/// # Errors
///
/// Returns a declined prompt as a cancellation, a changed stack as
/// `PLAN_STALE`, an uncovered capability as `APPROVAL_REQUIRED` or
/// `NATIVE_INJECTOR_NOT_ALLOWED`, or the acquisition, re-planning or preview
/// error unchanged.
pub fn prepare_stack_consent(
    plan: &mut CatalogPlan,
    request: PrepareConsent<'_>,
    prompter: &mut dyn InstallPrompter,
    replan: impl FnOnce(CacheUse) -> Result<CatalogPlan>,
) -> Result<PreparedConsent> {
    let PrepareConsent {
        store,
        roots,
        flags,
        allow_executable: _,
        interactive,
        cache,
        cache_use,
        transport,
        resolver,
        source_policy,
        control,
    } = request;
    let members = plan.members()?;
    let resolutions = stack_resolutions(&members, flags);
    let confirmed = ConfirmedStack::of(plan)?;
    if let Some(resolution) = resolutions
        .iter()
        .find(|resolution| resolution.uncovered.native_injector)
    {
        resolution.ensure_approved()?;
    }
    let unapproved: Vec<String> = resolutions
        .iter()
        .flat_map(|resolution| resolution.uncovered.executables.iter().cloned())
        .collect();
    if !interactive {
        if let Some(resolution) = resolutions
            .iter()
            .find(|resolution| !resolution.uncovered.executables.is_empty())
        {
            resolution.ensure_approved()?;
        }
    }
    if interactive {
        let member_prompts: Vec<StackMemberPrompt<'_>> = members
            .iter()
            .map(|planned| StackMemberPrompt {
                reference: planned.package.reference(),
                version: &planned.package.package.version,
                served: planned.served.is_some(),
                sources: &planned.package.package.sources,
                primary: planned.package.package.primary_source(),
            })
            .collect();
        let prompt = StackPrompt {
            installation: &plan.installation,
            members: &member_prompts,
            executables: &unapproved,
        };
        if !prompter.confirm_stack(&prompt)? {
            bail!("installation cancelled");
        }
    }
    let attempts = acquire_and_replan(
        plan,
        cache,
        cache_use,
        transport,
        source_policy,
        resolver,
        control,
        replan,
    )?;
    confirmed.verify(plan)?;
    let members = plan.members()?;
    let references: Vec<CatalogReference> = members
        .iter()
        .map(|planned| planned.package.reference())
        .collect();
    let approvals = executable_approvals(&references, &resolutions, interactive)?;
    let archives = archives_of(
        plan,
        &AcquiredArchives {
            archives: BTreeMap::new(),
            attempts: Vec::new(),
        },
    );
    let previews = preview_catalog_install(store, roots, plan, &archives, &approvals)?;
    let consent = Consent::reviewed(plan, approvals, &previews);
    Ok(PreparedConsent { consent, attempts })
}

/// The capability resolution of every stack member, in install order.
fn stack_resolutions(members: &[&PlannedRelease], flags: &Capabilities) -> Vec<ApprovalResolution> {
    members
        .iter()
        .map(|planned| {
            ApprovalResolution::new(
                planned.package.reference(),
                planned.needed.clone(),
                planned.stored.clone(),
                flags,
            )
        })
        .collect()
}

/// The selected release, which the plan keeps last.
fn selected_release(plan: &CatalogPlan) -> &PlannedRelease {
    plan.order
        .last()
        .expect("catalog plan ends with the selected release")
}
